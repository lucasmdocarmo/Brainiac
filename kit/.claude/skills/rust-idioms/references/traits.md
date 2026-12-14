# Traits, generics and the standard traits

How behaviour is abstracted in Rust: defining and implementing traits, generics and bounds,
`impl Trait` and `dyn Trait`, coherence, the conversion and comparison traits of the standard library,
iterators, operators, generic associated types, `async fn` in traits and const generics. A version in
brackets, such as (1.75), is the Rust release that stabilised the item; no tag means it predates Rust
1.56 (edition 2021).

Every example is a complete program. Each one was compiled and run on the Rust Playground with stable
Rust 1.100.1, edition 2024, passed Clippy 0.1.100 with its default lints and is left unchanged by
rustfmt, on 2026-12-07. The `async` example uses `tokio` 1.54.1.

## Choosing the abstraction

| You need | Use | Since |
|---|---|---|
| One function body for many types, chosen at compile time | a generic parameter with a bound: `fn f<T: Trait>(x: T)` | |
| The same, without naming the parameter | `impl Trait` in argument position | |
| To return a type you cannot or will not name (a closure, an iterator chain) | `impl Trait` in return position | |
| Values of different types in one collection, or a choice made at run time | `dyn Trait` behind a pointer: `&dyn Trait`, `Box<dyn Trait>`, `Arc<dyn Trait>` | |
| A closed set of alternatives known to the crate | an `enum` with `match`, not a trait | |
| One related type fixed by each implementation | an associated type | |
| Several implementations of the trait for one type | a generic parameter on the trait | |
| An associated type that borrows from `self` | a generic associated type | 1.65 |
| An async method in a trait | `async fn`, or `fn ... -> impl Future + Send` | 1.75 |
| A type parameterised by a number | a const generic parameter | |

## Defining and implementing traits

A trait lists methods, associated functions, associated types and associated constants. A method with
a body is a **default method**: implementations get it for free and may override it. A **supertrait**
(`trait Labelled: Display`) is a requirement on the implementing type, which the trait's default
methods can rely on.

```rust
use std::fmt::{self, Debug, Display};

trait Shape {
    const SIDES: u32; // associated constant

    fn area(&self) -> f64; // required

    /// Default method, written in terms of the required items.
    fn summary(&self) -> String {
        format!("{} sides, area {:.1}", Self::SIDES, self.area())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Rect {
    width: f64,
    height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Triangle {
    base: f64,
    height: f64,
}

impl Shape for Rect {
    const SIDES: u32 = 4;

    fn area(&self) -> f64 {
        self.width * self.height
    }
}

impl Shape for Triangle {
    const SIDES: u32 = 3;

    fn area(&self) -> f64 {
        0.5 * self.base * self.height
    }

    fn summary(&self) -> String {
        format!("triangle, area {:.1}", self.area()) // overrides the default
    }
}

/// Supertrait: whatever implements `Labelled` must also implement `Display`.
trait Labelled: Display {
    fn label(&self) -> String {
        format!("[{self}]")
    }
}

impl Display for Rect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}x{}", self.width, self.height)
    }
}

impl Labelled for Rect {}

/// A generic function: compiled once for each `S` it is used with.
fn largest<S: Shape>(shapes: &[S]) -> Option<&S> {
    shapes.iter().max_by(|a, b| a.area().total_cmp(&b.area()))
}

/// Several bounds read better in a `where` clause.
fn describe_all<S>(shapes: &[S]) -> Vec<String>
where
    S: Shape + Debug,
{
    shapes
        .iter()
        .map(|s| format!("{s:?}: {}", s.summary()))
        .collect()
}

/// `impl Trait` in argument position is an anonymous type parameter.
fn total_area(shapes: impl IntoIterator<Item = impl Shape>) -> f64 {
    shapes.into_iter().map(|shape| shape.area()).sum()
}

/// `impl Trait` in return position: one concrete type, chosen by the function and hidden from
/// the caller. Here it is an iterator adaptor type that cannot be written out.
fn squares(count: u32) -> impl Iterator<Item = Rect> {
    (1..=count).map(|n| {
        let side = f64::from(n);
        Rect {
            width: side,
            height: side,
        }
    })
}

fn main() {
    let rects = [
        Rect {
            width: 2.0,
            height: 3.0,
        },
        Rect {
            width: 1.0,
            height: 10.0,
        },
    ];
    assert_eq!(largest(&rects), Some(&rects[1]));
    assert_eq!(rects[0].summary(), "4 sides, area 6.0");
    assert_eq!(rects[0].label(), "[2x3]");
    assert_eq!(describe_all(&rects).len(), 2);

    let triangle = Triangle {
        base: 4.0,
        height: 3.0,
    };
    assert_eq!(triangle.summary(), "triangle, area 6.0");
    assert_eq!(Triangle::SIDES, 3);

    assert_eq!(total_area(rects), 16.0);
    assert_eq!(total_area(squares(3)), 14.0); // 1 + 4 + 9
}
```

- **Every return path of a function that returns `impl Trait` must produce the same concrete type.**
  To return one of several types, use an `enum` or `Box<dyn Trait>`.
- **In edition 2024 a returned `impl Trait` captures every generic parameter in scope, lifetimes
  included.** `+ use<..>` (1.82) lists the captures explicitly when that is too much.
- **Put bounds where they are needed**, on the `impl` block or the function, not on the struct
  definition. A bound on the struct must be repeated on every `impl` and every use.

## `dyn Trait` and dyn compatibility

A generic call is resolved at compile time and compiled separately for each type (static dispatch). A
`dyn Trait` value is a pointer to the data plus a pointer to a table of the type's methods, and the
call goes through that table (dynamic dispatch). `dyn Trait` has no known size, so it always sits
behind a pointer.

Only a **dyn-compatible** trait can be used as `dyn Trait`. "Dyn compatibility" is the Reference's
current term for what was called "object safety". The rules, from the Reference:

- every supertrait is dyn compatible, and `Sized` is not a supertrait;
- no associated constants, and no associated types with generic parameters;
- every method is dispatchable, or opts out with `where Self: Sized`. A dispatchable method has no
  type parameters, takes `&self`, `&mut self`, `Box<Self>`, `Rc<Self>`, `Arc<Self>` or a `Pin` of one
  of these, does not mention `Self` anywhere else, and is neither an `async fn` nor a method returning
  `impl Trait`.

A method that takes `self` by value does not make a trait dyn incompatible: it implies
`Self: Sized`, so it just cannot be called through `dyn Trait`. A trait that breaks the rules gives
error E0038 where `dyn Trait` is written.

```rust
use std::fmt::Debug;

trait Plugin: Debug {
    fn name(&self) -> &str;
    fn run(&mut self, input: &str) -> String;

    /// Generic, so not dispatchable. `where Self: Sized` keeps the trait dyn compatible:
    /// the method exists on concrete types only.
    fn run_all<I>(&mut self, inputs: I) -> Vec<String>
    where
        Self: Sized,
        I: IntoIterator<Item = String>,
    {
        inputs.into_iter().map(|input| self.run(&input)).collect()
    }
}

#[derive(Debug)]
struct Upper;

#[derive(Debug, Default)]
struct Numbered {
    calls: u32,
}

impl Plugin for Upper {
    fn name(&self) -> &str {
        "upper"
    }

    fn run(&mut self, input: &str) -> String {
        input.to_uppercase()
    }
}

impl Plugin for Numbered {
    fn name(&self) -> &str {
        "numbered"
    }

    fn run(&mut self, input: &str) -> String {
        self.calls += 1;
        format!("{}: {input}", self.calls)
    }
}

/// Dynamic dispatch: one compiled body, any mix of plugin types.
fn pipeline(plugins: &mut [Box<dyn Plugin + Send>], input: &str) -> String {
    let mut text = input.to_owned();
    for plugin in plugins.iter_mut() {
        text = plugin.run(&text);
    }
    text
}

/// Static dispatch: compiled once for each `P`.
fn twice<P: Plugin>(plugin: &mut P, input: &str) -> String {
    let once = plugin.run(input);
    plugin.run(&once)
}

/// Upcasting to a supertrait object is a plain coercion (1.86).
fn as_debug(plugin: &dyn Plugin) -> &dyn Debug {
    plugin
}

fn main() {
    let mut plugins: Vec<Box<dyn Plugin + Send>> =
        vec![Box::new(Upper), Box::new(Numbered::default())];
    assert_eq!(pipeline(&mut plugins, "ok"), "1: OK");
    assert_eq!(
        plugins.iter().map(|p| p.name()).collect::<Vec<_>>(),
        ["upper", "numbered"]
    );

    let mut numbered = Numbered::default();
    assert_eq!(twice(&mut numbered, "x"), "2: 1: x");
    assert_eq!(numbered.run_all([String::from("a")]), ["3: a"]);

    assert_eq!(format!("{:?}", as_debug(&Upper)), "Upper");
}
```

- **`Box<dyn Trait>` means `Box<dyn Trait + 'static>`**, and it is not `Send` or `Sync` unless the
  type says so: write `Box<dyn Trait + Send>` or `Arc<dyn Trait + Send + Sync>` for values that cross
  threads.
- **Prefer an `enum` when the crate knows every alternative.** A `match` is checked for
  exhaustiveness; a trait is open to implementations the crate never sees.
- Generics versus `dyn` is a trade between code size and an indirect call. Which one is faster for a
  given program is a question for a measurement (`.claude/rules/rust/performance.md`).

## Associated types or generic parameters

An **associated type** is chosen once by each implementation: `Iterator::Item`, `Deref::Target`. The
caller never has to say it. A **generic parameter on the trait** allows many implementations for one
type: `From<T>`, `Add<Rhs>`, `PartialEq<Rhs>`. Use an associated type unless a type really needs to
implement the trait more than once.

```rust
/// Each decoder produces exactly one output type.
trait Decoder {
    type Output;

    fn decode(&self, bytes: &[u8]) -> Option<Self::Output>;
}

struct Utf8;
struct BigEndianU16;

impl Decoder for Utf8 {
    type Output = String;

    fn decode(&self, bytes: &[u8]) -> Option<String> {
        String::from_utf8(bytes.to_vec()).ok()
    }
}

impl Decoder for BigEndianU16 {
    type Output = u16;

    fn decode(&self, bytes: &[u8]) -> Option<u16> {
        Some(u16::from_be_bytes(bytes.try_into().ok()?))
    }
}

/// One type may be scaled by several factor types, so the factor is a parameter of the trait.
trait Scale<Factor> {
    fn scale(self, by: Factor) -> Self;
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Meters(f64);

impl Scale<f64> for Meters {
    fn scale(self, by: f64) -> Self {
        Meters(self.0 * by)
    }
}

impl Scale<u32> for Meters {
    fn scale(self, by: u32) -> Self {
        Meters(self.0 * f64::from(by))
    }
}

fn decode_all<D: Decoder>(decoder: &D, chunks: &[&[u8]]) -> Vec<D::Output> {
    chunks
        .iter()
        .filter_map(|chunk| decoder.decode(chunk))
        .collect()
}

/// A bound can fix the associated type.
fn joined(decoder: &impl Decoder<Output = String>, chunks: &[&[u8]]) -> String {
    decode_all(decoder, chunks).join(" ")
}

fn main() {
    assert_eq!(decode_all(&BigEndianU16, &[&[0x01, 0x00], &[0xff]]), [256]);
    assert_eq!(joined(&Utf8, &[b"dyn", b"compatible"]), "dyn compatible");
    assert_eq!(Meters(2.0).scale(1.5), Meters(3.0));
    assert_eq!(Meters(2.0).scale(4_u32), Meters(8.0));
}
```

## Blanket implementations, extension traits and sealed traits

- A **blanket implementation** implements a trait for every type that meets a bound:
  `impl<T: Display> Banner for T`. The standard library's `impl<T: Display> ToString for T` is one.
  After a blanket implementation no narrower implementation of the same trait can be added: the two
  would overlap (E0119).
- An **extension trait** adds methods to a type the crate does not own, by defining a local trait and
  implementing it for that type. Callers must import the trait to see the methods.
- A **sealed trait** has a supertrait in a private module, so no other crate can implement it. The
  author can then add methods without breaking anyone.

```rust
use std::fmt::Display;

/// Blanket implementation: every `Display` type gets `banner`.
trait Banner {
    fn banner(&self) -> String;
}

impl<T: Display + ?Sized> Banner for T {
    fn banner(&self) -> String {
        format!("== {self} ==")
    }
}

/// Extension trait for `str`, a type this crate does not own.
trait Shorten {
    fn shorten(&self, max_chars: usize) -> String;
}

impl Shorten for str {
    fn shorten(&self, max_chars: usize) -> String {
        // Count characters, not bytes: cutting inside a multi-byte character would panic.
        match self.char_indices().nth(max_chars) {
            Some((end, _)) => format!("{}...", &self[..end]),
            None => self.to_owned(),
        }
    }
}

mod units {
    mod private {
        pub trait Sealed {}
    }

    /// Usable everywhere, implementable only in this module.
    pub trait Unit: private::Sealed {
        const SUFFIX: &'static str;
    }

    pub struct Seconds;
    pub struct Bytes;

    impl private::Sealed for Seconds {}
    impl private::Sealed for Bytes {}

    impl Unit for Seconds {
        const SUFFIX: &'static str = "s";
    }

    impl Unit for Bytes {
        const SUFFIX: &'static str = "B";
    }
}

fn show<U: units::Unit>(amount: u64) -> String {
    format!("{amount} {}", U::SUFFIX)
}

fn main() {
    assert_eq!(42.banner(), "== 42 ==");
    assert_eq!("done".banner(), "== done ==");

    assert_eq!("héllo wörld".shorten(5), "héllo...");
    assert_eq!("short".shorten(10), "short");

    assert_eq!(show::<units::Seconds>(30), "30 s");
    assert_eq!(show::<units::Bytes>(512), "512 B");
}
```

## Coherence, the orphan rule and the newtype pattern

**Coherence**: for any trait and type there is at most one implementation in the whole program. Two
rules enforce it. Implementations must not overlap (E0119). And the **orphan rule** (E0117): an
`impl Trait for Type` is allowed only if the trait is defined in the current crate, or at least one of
the types involved is. The Reference gives the precise form for generic implementations.

So a crate cannot implement a foreign trait for a foreign type: no `impl Display for Vec<u8>`. The
answer is a **newtype**: a local tuple struct with one field. The same pattern gives a value an
invariant and a meaning the compiler checks, as `Percent` does in the next section.

```rust
use std::fmt;

/// `Vec<String>` and `Display` both belong to the standard library. The wrapper is local.
struct CommaSeparated(Vec<String>);

impl fmt::Display for CommaSeparated {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, item) in self.0.iter().enumerate() {
            if index > 0 {
                f.write_str(", ")?;
            }
            f.write_str(item)?;
        }
        Ok(())
    }
}

/// A local trait may be implemented for a foreign type.
trait Checksum {
    fn checksum(&self) -> u8;
}

impl Checksum for [u8] {
    fn checksum(&self) -> u8 {
        self.iter().fold(0, |sum, byte| sum.wrapping_add(*byte))
    }
}

/// Newtypes also stop two values of the same primitive type from being swapped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct UserId(u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct OrderId(u64);

fn receipt(user: UserId, order: OrderId) -> String {
    format!("user {} order {}", user.0, order.0)
}

fn main() {
    let list = CommaSeparated(vec![String::from("a"), String::from("b")]);
    assert_eq!(list.to_string(), "a, b");
    assert_eq!([250_u8, 10].checksum(), 4);
    assert_eq!(receipt(UserId(7), OrderId(1200)), "user 7 order 1200");
    // receipt(OrderId(1200), UserId(7)) does not compile: the arguments are different types.
}
```

Because users of a type cannot add foreign traits to it later, derive the common ones a public type
can honestly support: `Debug`, `Clone`, `PartialEq`, `Eq`, `Hash`, `Default`
(`.claude/rules/rust/coding-style.md`).

## Conversion traits

| Trait | Meaning | Notes |
|---|---|---|
| `From<T>` | a conversion that cannot fail | implement `From`; `Into` then exists through a blanket implementation. In bounds, ask for `Into<T>` |
| `TryFrom<T>` | a conversion that can fail | has an associated `Error` type; `TryInto` follows |
| `AsRef<T>` | a cheap reference-to-reference view | `impl AsRef<Path>` accepts `&str`, `String`, `PathBuf`, `&Path` |
| `Borrow<T>` | like `AsRef`, with a promise | the borrowed form must have the same `Eq`, `Ord` and `Hash` as the owned one. This is what lets a `HashMap<String, V>` be searched with a `&str` |
| `Deref` | `*x`, and automatic coercion of `&x` to `&Target` | for types that act as a pointer to, or an owner of, their target |
| `FromStr` | parsing from text | what `str::parse` calls |

`as` between numeric types is not a conversion trait: an integer cast to a narrower type truncates and a
float cast to an integer saturates, both without a signal. Use
`From` where the conversion is lossless and `TryFrom` where it is not.

**When not to implement `Deref`.** The `Deref` documentation says to implement it when the type
behaves transparently like its target, the call is cheap and users will not be surprised by the
coercion; and not to when it could fail, when the type's own methods could collide with the target's,
or when the coercion should not become part of the public API. In particular, do not use `Deref` to
make a newtype inherit the methods of the type it wraps: that undoes the reason for the newtype. Add
the few methods needed, or `AsRef`.

```rust
use std::borrow::Borrow;
use std::collections::HashMap;
use std::hash::Hash;
use std::ops::Deref;
use std::path::Path;

/// A whole number from 0 to 100. In a real crate the field is private, so `TryFrom` is the only way in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Percent(u8);

#[derive(Debug, PartialEq, Eq)]
struct OutOfRange(u32);

impl TryFrom<u32> for Percent {
    type Error = OutOfRange;

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        match u8::try_from(value) {
            Ok(small) if small <= 100 => Ok(Percent(small)),
            _ => Err(OutOfRange(value)),
        }
    }
}

/// Every Percent is a valid fraction, so this direction cannot fail.
impl From<Percent> for f64 {
    fn from(percent: Percent) -> f64 {
        f64::from(percent.0) / 100.0
    }
}

/// `AsRef`: one function for every type that can be viewed as a path.
fn extension(path: impl AsRef<Path>) -> Option<String> {
    Some(path.as_ref().extension()?.to_str()?.to_owned())
}

/// `Borrow`: look up with a `&str` whether the keys are `String` or `&str`.
fn hits<K: Borrow<str> + Hash + Eq>(counts: &HashMap<K, u32>, word: &str) -> u32 {
    counts.get(word).copied().unwrap_or(0)
}

/// A sorted list. It owns its elements and reads exactly like a slice, so `Deref` to `[i32]` fits.
/// There is no `DerefMut`: mutable access could break the ordering.
struct Sorted(Vec<i32>);

impl Sorted {
    fn new(mut values: Vec<i32>) -> Self {
        values.sort_unstable();
        Self(values)
    }
}

impl Deref for Sorted {
    type Target = [i32];

    fn deref(&self) -> &[i32] {
        &self.0
    }
}

fn main() {
    assert_eq!(Percent::try_from(40), Ok(Percent(40)));
    assert_eq!(Percent::try_from(140), Err(OutOfRange(140)));
    let half: Result<Percent, _> = 50_u32.try_into(); // TryInto comes with TryFrom
    assert_eq!(half.map(f64::from), Ok(0.5));
    let fraction: f64 = Percent(25).into(); // Into comes with From
    assert_eq!(fraction, 0.25);

    assert_eq!(extension("notes/today.md").as_deref(), Some("md"));
    assert_eq!(extension(String::from("Makefile")), None);

    let owned: HashMap<String, u32> = HashMap::from([(String::from("rust"), 3)]);
    let borrowed: HashMap<&str, u32> = HashMap::from([("rust", 5)]);
    assert_eq!(
        (
            hits(&owned, "rust"),
            hits(&borrowed, "rust"),
            hits(&owned, "go")
        ),
        (3, 5, 0)
    );

    let sorted = Sorted::new(vec![5, 1, 4]);
    assert_eq!(sorted.first(), Some(&1)); // slice methods through Deref
    assert_eq!(sorted.binary_search(&4), Ok(1));
    assert_eq!(sorted.len(), 3);
}
```

## Iterators

`Iterator` has one required method, `next`, and an associated type `Item`. Everything else (`map`,
`filter`, `sum`, `collect` and the rest) is a default method built on `next`.

- **Adaptors are lazy.** `map`, `filter`, `take` and the like return a new iterator and do no work
  until something consumes it: a `for` loop, `collect`, `sum`, `count`, `for_each`. An adaptor chain
  whose result is dropped is an `unused_must_use` warning.
- **Three ways to iterate a collection.** `iter()` yields `&T`, `iter_mut()` yields `&mut T`,
  `into_iter()` consumes the collection and yields `T`. `for x in &v` uses the first, `for x in &mut v`
  the second, `for x in v` the third.
- **Implement `IntoIterator` for `&YourCollection`** so that it works in a `for` loop.
- **Return `impl Iterator<Item = T>`** from a function instead of collecting into a `Vec` when the
  caller may not need all of it.
- `collect` builds any type that implements `FromIterator`: `Vec`, `String`, `HashMap`, `BTreeSet`,
  and `Result<Vec<T>, E>` or `Option<Vec<T>>`, which stop at the first failure.

```rust
use std::collections::BTreeMap;

/// Counts down from `remaining` to 1.
struct Countdown {
    remaining: usize,
}

impl Iterator for Countdown {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        let current = self.remaining;
        self.remaining = current.checked_sub(1)?; // None at zero ends the iteration
        Some(current)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining)) // lets `collect` reserve the right capacity
    }
}

struct Playlist {
    tracks: Vec<String>,
}

impl<'a> IntoIterator for &'a Playlist {
    type Item = &'a String;
    type IntoIter = std::slice::Iter<'a, String>;

    fn into_iter(self) -> Self::IntoIter {
        self.tracks.iter()
    }
}

/// Lazy: the caller decides how many to take.
fn evens(limit: u32) -> impl Iterator<Item = u32> {
    (0..limit).filter(|n| n % 2 == 0)
}

fn main() {
    assert_eq!(Countdown { remaining: 3 }.collect::<Vec<_>>(), [3, 2, 1]);
    assert_eq!(Countdown { remaining: 4 }.map(|n| n * n).sum::<usize>(), 30);

    let playlist = Playlist {
        tracks: vec![
            String::from("intro"),
            String::from("theme"),
            String::from("outro"),
        ],
    };
    let mut titles = Vec::new();
    for track in &playlist {
        titles.push(track.to_uppercase());
    }
    assert_eq!(titles, ["INTRO", "THEME", "OUTRO"]);

    let words = ["pear", "fig", "plum", "apple", "kiwi"];

    let by_length: BTreeMap<usize, Vec<&str>> =
        words.iter().fold(BTreeMap::new(), |mut map, word| {
            map.entry(word.len()).or_default().push(*word);
            map
        });
    assert_eq!(by_length.get(&4), Some(&vec!["pear", "plum", "kiwi"]));

    let numbered: Vec<String> = words
        .iter()
        .enumerate()
        .skip(1)
        .step_by(2)
        .map(|(i, w)| format!("{i}:{w}"))
        .collect();
    assert_eq!(numbered, ["1:fig", "3:apple"]);

    assert_eq!(words.iter().position(|w| w.starts_with('a')), Some(3));
    assert_eq!(words.iter().max_by_key(|w| w.len()), Some(&"apple"));
    assert!(words.iter().all(|w| w.len() >= 3) && words.iter().any(|w| w.contains('g')));

    let (short, long): (Vec<&str>, Vec<&str>) = words.iter().partition(|w| w.len() <= 3);
    assert_eq!((short.len(), long.len()), (1, 4));

    let pairs: Vec<(u32, char)> = evens(100).zip("abc".chars()).collect(); // stops at the shorter one
    assert_eq!(pairs, [(0, 'a'), (2, 'b'), (4, 'c')]);

    let rising = [1, 3, 6, 10].windows(2).all(|pair| pair[0] < pair[1]);
    let sums: Vec<i32> = [1, 2, 3, 4, 5]
        .chunks(2)
        .map(|chunk| chunk.iter().sum())
        .collect();
    assert!(rising);
    assert_eq!(sums, [3, 7, 5]);

    let parsed: Result<Vec<u8>, _> = ["1", "2", "x"].iter().map(|s| s.parse::<u8>()).collect();
    assert!(parsed.is_err()); // stopped at the first error

    let powers: Vec<u32> = std::iter::successors(Some(1_u32), |n| n.checked_mul(10))
        .take(4)
        .collect();
    assert_eq!(powers, [1, 10, 100, 1000]);
}
```

## Operators, `Default`, `Display` and `Debug`

- **Operators** are traits in `std::ops`: `Add`, `Sub`, `Mul`, `Neg`, `Index`, and the assigning
  forms `AddAssign` and so on. Implement one only where the operator means what a reader expects from
  arithmetic or indexing.
- **`Default`** gives a type a conventional starting value. Derive it when every field's default is
  right; on an enum, mark the default variant with `#[default]` (1.62). It makes struct update syntax
  useful: `Options { retries: 3, ..Default::default() }`.
- **`Debug`** is for the programmer and should exist on every public type: derive it. Write it by
  hand for a type that holds a secret, so the secret is never printed (`.claude/rules/rust/security.md`).
- **`Display`** is for the user. It cannot be derived. Implementing it provides `to_string()` through
  the standard blanket implementation of `ToString`; do not implement `ToString` directly.

```rust
use std::fmt;
use std::ops::{Add, AddAssign, Mul, Neg, Sub};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Vec2 {
    x: f64,
    y: f64,
}

impl Add for Vec2 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            x: self.x + other.x,
            y: self.y + other.y,
        }
    }
}

impl Sub for Vec2 {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self {
            x: self.x - other.x,
            y: self.y - other.y,
        }
    }
}

/// The right-hand side may be another type: `Mul<f64>` is scaling.
impl Mul<f64> for Vec2 {
    type Output = Self;

    fn mul(self, factor: f64) -> Self {
        Self {
            x: self.x * factor,
            y: self.y * factor,
        }
    }
}

impl Neg for Vec2 {
    type Output = Self;

    fn neg(self) -> Self {
        Self {
            x: -self.x,
            y: -self.y,
        }
    }
}

impl AddAssign for Vec2 {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl fmt::Display for Vec2 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({:.1}, {:.1})", self.x, self.y)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Mode {
    #[default]
    Fast,
    Careful,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Options {
    mode: Mode,
    retries: u8,
    label: String,
}

/// `Debug` by hand: a placeholder, so neither the token nor its length is printed.
struct ApiToken(String);

impl fmt::Debug for ApiToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiToken(<redacted>)")
    }
}

impl ApiToken {
    /// The one place the secret leaves the type: the request header.
    fn authorization(&self) -> String {
        format!("Bearer {}", self.0)
    }
}

fn main() {
    let a = Vec2 { x: 1.0, y: 2.0 };
    let b = Vec2 { x: 0.5, y: -1.0 };
    assert_eq!(a + b, Vec2 { x: 1.5, y: 1.0 });
    assert_eq!((a - b) * 2.0, Vec2 { x: 1.0, y: 6.0 });
    assert_eq!(-a, Vec2 { x: -1.0, y: -2.0 });
    let mut position = Vec2::default();
    position += a;
    assert_eq!(position.to_string(), "(1.0, 2.0)");

    let options = Options {
        retries: 3,
        mode: Mode::Careful,
        ..Default::default()
    };
    assert_eq!(options.label, "");
    assert_eq!(Options::default().mode, Mode::Fast);
    assert_eq!(format!("{:?}", Mode::Careful), "Careful");
    assert!(format!("{options:#?}").contains("retries: 3")); // {:#?} is the multi-line form

    let token = ApiToken(String::from("s3cr3t"));
    assert_eq!(format!("{token:?}"), "ApiToken(<redacted>)");
    assert!(token.authorization().starts_with("Bearer "));
}
```

## `PartialEq`, `Eq`, `Hash`, `PartialOrd`, `Ord`: keep them consistent

The collections rely on these agreeing with each other. The compiler cannot check it.

| Requirement | Who relies on it |
|---|---|
| `a == b` implies `hash(a) == hash(b)` | `HashMap`, `HashSet` |
| `partial_cmp(a, b) == Some(cmp(a, b))`, and `cmp` returns `Equal` exactly when `a == b` | `BTreeMap`, `BTreeSet`, `sort`, `binary_search` |
| `Eq`: `==` is reflexive, symmetric and transitive | every keyed collection |
| `Borrow<T>`: the borrowed form compares and hashes like the owned one | `get(&borrowed)` on maps and sets |

- **Derive them together, or write them together.** Deriving `Hash` next to a hand-written
  `PartialEq` is the usual mistake; Clippy denies it by default (`derived_hash_with_manual_eq`, and
  `derive_ord_xor_partial_ord` for the ordering pair).
- **Derived ordering is lexicographic**: fields are compared in declaration order, and enum variants
  by discriminant, which by default is the order they are written in.
- **`f32` and `f64` are `PartialEq` and `PartialOrd` only**, because `NaN != NaN`. A type with a float
  field cannot derive `Eq`, `Ord` or `Hash`. To order floats, use `f64::total_cmp`.
- **Write `partial_cmp` as `Some(self.cmp(other))`** when the type is `Ord`, so the two cannot differ.
- Breaking these rules is a logic error. The resulting behaviour is unspecified (a lookup may miss
  an entry that is there, a sort may panic), but it is not undefined behaviour.

```rust
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use std::hash::{Hash, Hasher};

/// A header name: compares, hashes and sorts without regard to ASCII case.
#[derive(Debug, Clone)]
struct HeaderName(String);

impl HeaderName {
    fn folded(&self) -> impl Iterator<Item = u8> + '_ {
        self.0.bytes().map(|byte| byte.to_ascii_lowercase())
    }
}

impl PartialEq for HeaderName {
    fn eq(&self, other: &Self) -> bool {
        self.0.eq_ignore_ascii_case(&other.0)
    }
}

impl Eq for HeaderName {}

impl Hash for HeaderName {
    /// Hashes the same folded bytes that `eq` compares, so equal names hash equally.
    fn hash<H: Hasher>(&self, state: &mut H) {
        for byte in self.folded() {
            state.write_u8(byte);
        }
        state.write_usize(self.0.len());
    }
}

impl Ord for HeaderName {
    fn cmp(&self, other: &Self) -> Ordering {
        self.folded().cmp(other.folded())
    }
}

impl PartialOrd for HeaderName {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn main() {
    let lower = HeaderName(String::from("content-type"));
    let mixed = HeaderName(String::from("Content-Type"));
    assert_eq!(lower, mixed);
    assert_eq!(lower.cmp(&mixed), Ordering::Equal);

    let mut headers = HashMap::new();
    headers.insert(lower, "text/plain");
    assert_eq!(headers.get(&mixed), Some(&"text/plain")); // found: same hash, equal keys
    assert_eq!(
        headers.insert(mixed.clone(), "text/html"),
        Some("text/plain")
    );
    assert_eq!(headers.len(), 1);

    let names: BTreeSet<HeaderName> = ["Accept", "accept", "Host"]
        .into_iter()
        .map(|name| HeaderName(name.to_owned()))
        .collect();
    assert_eq!(names.len(), 2);

    // Floats: no `Ord`, so sort with an explicit total order.
    let mut readings = [2.5, -1.0, 9.75];
    readings.sort_by(f64::total_cmp);
    assert_eq!(readings, [-1.0, 2.5, 9.75]);
}
```

`HeaderName` must not implement `Borrow<str>`: a `str` compares case-sensitively, so the promise in
the table would be broken.

## Generic associated types (1.65)

A generic associated type (GAT) is an associated type with its own generic parameters, most often a
lifetime. It lets a trait method return something that borrows from `self`, which `Iterator` cannot
express: `Iterator::Item` is one fixed type, so its items can never borrow from the iterator itself.

```rust
/// An iterator whose items borrow from the iterator, so only one item is alive at a time.
trait LendingIterator {
    type Item<'a>
    where
        Self: 'a;

    fn next(&mut self) -> Option<Self::Item<'_>>;
}

/// Overlapping mutable windows over a slice. As a std `Iterator` this could not exist:
/// two windows alive at once would be two `&mut` to the same elements.
struct WindowsMut<'s, T> {
    slice: &'s mut [T],
    start: usize,
    width: usize,
}

impl<'s, T> LendingIterator for WindowsMut<'s, T> {
    type Item<'a>
        = &'a mut [T]
    where
        Self: 'a;

    fn next(&mut self) -> Option<Self::Item<'_>> {
        let end = self.start.checked_add(self.width)?;
        let window = self.slice.get_mut(self.start..end)?;
        self.start += 1;
        Some(window)
    }
}

fn main() {
    let mut values = [1, 2, 3, 4];
    let mut windows = WindowsMut {
        slice: &mut values,
        start: 0,
        width: 2,
    };
    while let Some(window) = windows.next() {
        if let [previous, current] = window {
            *current += *previous; // running total
        }
    }
    assert_eq!(values, [1, 3, 6, 10]);
}
```

A trait with a GAT is not dyn compatible. A `for` loop does not work with a lending iterator: use
`while let`, as above.

## `async fn` in traits (1.75)

A trait may declare `async fn`, and a method that returns `impl Trait`. Three limits apply in Rust
1.100:

1. **The returned future's `Send`-ness is not part of the trait.** Generic code cannot require
   `T::method(..): Send`: that syntax (return type notation) is still unstable. A work-stealing
   executor such as Tokio's multi-thread runtime needs spawned futures to be `Send`, so a trait meant
   for such use declares the method as `fn ... -> impl Future<Output = T> + Send`. Implementations may
   still write `async fn`.
2. **`async fn` in a public trait triggers the `async_fn_in_trait` warning**, for the reason above:
   the choice cannot be changed later without a breaking change. The `trait-variant` crate
   (rust-lang, 0.1) generates a `Send` variant of a trait from one definition.
3. **Such a trait is not dyn compatible** (E0038). For `dyn Trait`, return a boxed future,
   `Pin<Box<dyn Future<Output = T> + Send + '_>>`. The `async-trait` crate (0.1) writes that signature
   for you: every call returns a boxed future.

```rust
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

/// Used only inside this crate and never spawned: plain `async fn`.
trait Lookup {
    async fn lookup(&self, key: &str) -> Option<String>;
}

/// Futures of this trait can be spawned: the `Send` bound is in the signature.
trait Fetch: Send + Sync {
    fn fetch(&self, key: &str) -> impl Future<Output = Option<String>> + Send;
}

/// Dyn compatible: the future is boxed.
trait DynFetch: Send + Sync {
    fn fetch_boxed<'a>(
        &'a self,
        key: &'a str,
    ) -> Pin<Box<dyn Future<Output = Option<String>> + Send + 'a>>;
}

struct Memory(HashMap<String, String>);

impl Lookup for Memory {
    async fn lookup(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
}

impl Fetch for Memory {
    async fn fetch(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
}

impl DynFetch for Memory {
    fn fetch_boxed<'a>(
        &'a self,
        key: &'a str,
    ) -> Pin<Box<dyn Future<Output = Option<String>> + Send + 'a>> {
        Box::pin(async move { self.0.get(key).cloned() })
    }
}

async fn length<L: Lookup>(source: &L, key: &str) -> usize {
    source.lookup(key).await.map_or(0, |value| value.len())
}

/// Compiles because `Fetch::fetch` promises a `Send` future. With `Lookup` it would not.
fn spawn_fetch<F: Fetch + 'static>(
    source: Arc<F>,
    key: String,
) -> tokio::task::JoinHandle<Option<String>> {
    tokio::spawn(async move { source.fetch(&key).await })
}

#[tokio::main]
async fn main() {
    let memory = Arc::new(Memory(HashMap::from([(
        String::from("region"),
        String::from("eu-west"),
    )])));

    assert_eq!(length(memory.as_ref(), "region").await, 7);

    let spawned = spawn_fetch(Arc::clone(&memory), String::from("region")).await;
    assert_eq!(spawned.ok().flatten().as_deref(), Some("eu-west"));

    let dynamic: Arc<dyn DynFetch> = memory;
    assert_eq!(dynamic.fetch_boxed("missing").await, None);
}
```

## Const generics

A const generic parameter is a value in the type: `[T; N]` is the built-in case. The parameter's type
must be an integer type, `bool` or `char`.

- Default values for const parameters: (1.59). An inferred const argument written `_`: (1.89).
- A const parameter can be used as a value and as an array length, but not inside an expression in a
  type: `[u8; N + 1]` is rejected on stable 1.100.

```rust
#[derive(Debug, Clone, Copy, PartialEq)]
struct Matrix<const ROWS: usize, const COLS: usize> {
    cells: [[i32; COLS]; ROWS],
}

impl<const ROWS: usize, const COLS: usize> Matrix<ROWS, COLS> {
    /// The dimensions are part of the type, so a transposed 2x3 matrix is a 3x2 matrix.
    fn transpose(&self) -> Matrix<COLS, ROWS> {
        let mut cells = [[0; ROWS]; COLS];
        for (r, row) in self.cells.iter().enumerate() {
            for (c, value) in row.iter().enumerate() {
                cells[c][r] = *value;
            }
        }
        Matrix { cells }
    }
}

/// A fixed-capacity ring of the last `N` samples. `N` defaults to 4 (1.59).
struct Recent<const N: usize = 4> {
    samples: [u32; N],
    next: usize,
}

impl<const N: usize> Recent<N> {
    fn new() -> Self {
        Self {
            samples: [0; N],
            next: 0,
        }
    }

    fn push(&mut self, sample: u32) {
        if let Some(slot) = self.samples.get_mut(self.next) {
            *slot = sample;
            self.next = (self.next + 1) % N;
        }
    }

    fn total(&self) -> u32 {
        self.samples.iter().sum()
    }
}

/// Works for an array of any length, with no slice and no allocation.
fn largest<const N: usize>(values: [i32; N]) -> Option<i32> {
    values.into_iter().max()
}

fn main() {
    let matrix = Matrix {
        cells: [[1, 2, 3], [4, 5, 6]],
    }; // Matrix<2, 3>, inferred
    let flipped: Matrix<3, 2> = matrix.transpose();
    assert_eq!(flipped.cells, [[1, 4], [2, 5], [3, 6]]);

    let mut recent: Recent = Recent::new(); // the default, N = 4
    for sample in 1..=6 {
        recent.push(sample);
    }
    assert_eq!(recent.total(), 3 + 4 + 5 + 6);
    let mut pair = Recent::<2>::new();
    pair.push(9);
    assert_eq!(pair.total(), 9);

    assert_eq!(largest([3, 9, 4]), Some(9));
    assert_eq!(largest::<0>([]), None);
    let zeros: [u8; 3] = [0; _]; // inferred length (1.89)
    assert_eq!(zeros.len(), 3);
}
```

## Marker traits and `PhantomData`

A marker trait has no methods; it states a property. `Send` (a value may move to another thread) and
`Sync` (a `&T` may be shared between threads) are **auto traits**: the compiler implements them for a
type when all its fields have them. `Sized`, `Copy` and `Unpin` are the other markers met most often.
Implementing `Send` or `Sync` by hand is `unsafe` and falls under foundation 1 of
`.claude/brainiac/rust.md`.

`PhantomData<T>` is a zero-sized field that makes a type act as if it held a `T`. A common safe use
is the **type-state** pattern: a state that exists only in the type, so that calling a method in the
wrong state does not compile.

```rust
use std::marker::PhantomData;

struct Draft;
struct Published;

struct Post<State> {
    body: String,
    _state: PhantomData<State>,
}

impl Post<Draft> {
    fn new() -> Self {
        Self {
            body: String::new(),
            _state: PhantomData,
        }
    }

    fn write(mut self, text: &str) -> Self {
        self.body.push_str(text);
        self
    }

    /// Consumes the draft: there is no way to keep editing afterwards.
    fn publish(self) -> Post<Published> {
        Post {
            body: self.body,
            _state: PhantomData,
        }
    }
}

impl Post<Published> {
    fn body(&self) -> &str {
        &self.body
    }
}

fn assert_send_sync<T: Send + Sync>() {}

fn main() {
    let post = Post::<Draft>::new()
        .write("hello")
        .write(", world")
        .publish();
    assert_eq!(post.body(), "hello, world");
    // Post::<Draft>::new().body() does not compile: `body` exists only on Post<Published>.

    assert_send_sync::<Post<Published>>(); // auto traits: derived from the fields
    assert_eq!(
        std::mem::size_of::<Post<Draft>>(),
        std::mem::size_of::<String>()
    );
}
```

Trait implementations that can be evaluated in a `const` context (`impl const Trait for T`) are
not available on stable Rust 1.100: they are nightly-only, behind the feature `const_trait_impl`
(Rust Unstable Book, tracking issue 143874).
