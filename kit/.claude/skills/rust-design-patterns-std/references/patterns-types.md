# Patterns in the type system: newtype, parsing, typestate, builders, guards, conversions, errors

Patterns that move a rule from a comment or a run-time check into a type, so the compiler
enforces it and the check runs once. The basic forms of newtypes, sealed traits, extension
traits and the conversion traits are in `.claude/skills/rust-idioms/references/traits.md`; the
short form of typestate and sealed traits is in
`.claude/skills/advanced-rust-engineering/references/traits-and-type-system.md`. This file adds
the details that decide whether the pattern is correct and free at run time, in Rust 1.100.

Sources: the Rust API Guidelines (checklist and the type-safety, predictability, flexibility,
dependability and future-proofing chapters), the pages of `std::option` ("Representation"),
`PhantomData`, `mem::DropGuard`, `From`, `TryFrom`, `AsRef`, `Borrow`, the Rustonomicon's
`PhantomData` chapter, the Reference's type-layout chapter, and serde's container attributes.

## Newtype

- **A newtype is free at run time**: a one-field struct has the size of its field. Its layout
  is guaranteed to equal the field's only with `#[repr(transparent)]` (the Reference); with the
  default representation it is what the compiler happens to do. Use `repr(transparent)` when
  anything depends on the layout: FFI, `transmute`, or the niche guarantee below.
- **A niche survives a transparent newtype**: `std::option` guarantees `Option<T>` the size of
  `T` for `NonZero*`, references, `Box`, `NonNull`, function pointers, and a
  `#[repr(transparent)]` struct around one of them. `Option<Quantity>` below is 4 bytes.
- **What it buys**: units and identities the compiler keeps apart (C-NEWTYPE: `Price` cannot be
  passed as a `Quantity`), a different trait implementation for the same data (an `Ord` by
  another key, as `std::cmp::Reverse` does), a foreign trait on a foreign type (the orphan
  rule), and an implementation that can change behind a stable name (C-NEWTYPE-HIDE).
- **Don't implement `Deref` to "inherit" the inner type's methods** (C-DEREF: only smart
  pointers implement `Deref`). It exposes every method of the inner type, including the ones
  that break the newtype's invariant; `references/api-and-anti-patterns.md` shows the failure.
  Forward the methods you mean to offer, or implement `AsRef<Inner>` for read access.

## Parse, don't validate

The phrase is Alexis King's (2019): instead of checking input and passing the same raw value
on, turn it into a type that can only hold valid values, once, at the boundary.

- **Make invalid states unrepresentable**: private fields, and constructors (`FromStr`,
  `TryFrom`, a `fn parse(...) -> Result<Self, _>`) that are the only way in. Code past the
  boundary takes `Symbol`, not `&str`, and never checks again.
- **Choose a representation that also helps the hot path**: a symbol of at most 8 ASCII
  capitals fits in `[u8; 8]` plus a length, so it is `Copy`, compares as bytes and never
  allocates.
- **Keep the invariant on every path in**: `Default`, `serde::Deserialize`, `unsafe`
  constructors and public fields all bypass the parser. With serde, route deserialisation
  through the parser with the container attribute `#[serde(try_from = "String")]` (serde's
  documentation: the type then must implement `TryFrom<String>` with a `Display` error).
- **An invariant broken inside the type is a bug**, so an `expect` that names the invariant
  (as `Symbol::as_str` does) is a legitimate panic (foundation 2 in
  `.claude/brainiac/rust.md`); bad input is never handled that way.

## Typestate

- **Each state is a type parameter**, transitions consume `self` and return the next state,
  and methods exist only on the states where they make sense. A misuse is a compile error and
  the run-time check disappears.
- **The marker costs nothing**: zero-sized types and `PhantomData` occupy no space;
  `size_of::<Order<Draft>>() == size_of::<Order<Checked>>()` in the example.
- **Pick the `PhantomData` form on purpose.** The Rustonomicon's table: `PhantomData<S>` acts as
  if the type owned an `S` (inheriting its `Send` and `Sync`, and taking part in drop check);
  `PhantomData<fn() -> S>` is covariant and always `Send + Sync`. For state markers that are
  plain unit structs both work; for a marker that may be a non-`Send` type, the function-pointer
  form keeps the outer type `Send`.
- **Limits**: the state must be known at compile time. A state chosen at run time (read from a
  message, stored in a collection of mixed states) needs an `enum`; typestate then only moves
  the check to one `match`. Many orthogonal states multiply type parameters; stop at two or
  three.

## Builders

- **Use one for many optional parameters or for validation across fields** (C-BUILDER); for
  two or three required values, a constructor that takes them is clearer.
- **The API Guidelines prefer non-consuming builders** (`&mut self -> &mut Self` setters and a
  `build(&self)` terminal, the shape of `std::process::Command`): they work in a chain and in a
  loop. A consuming builder (`self -> Self`) fits when the terminal method must move owned parts
  into the result.
- **`build` returns `Result`** when fields can conflict or be missing; or make missing required
  fields a compile error with a typestate builder. Crates generate either form (`bon` 3,
  `typed-builder` 0.23); check the generated code's compile-time cost before adopting one.
- **Mark the builder `#[must_use]`**: a builder whose result is dropped did nothing.
- **A builder is set-up code.** Building per message allocates whatever the builder holds; build
  once and reuse, or build into a preallocated slot.

## RAII guards

- **A guard is a value whose `Drop` restores something**: a lock released, a transaction rolled
  back, a length truncated, a metric recorded. It runs on every exit path, including `?` and
  unwinding panics. It does not run on `process::exit` or an abort (`panic = "abort"`; the
  `Drop` documentation adds that a panic inside a destructor during unwinding "will likely
  abort"), nor when the guard is leaked with `mem::forget`, which is safe code: never let
  soundness depend on a destructor running.
- **`std::mem::DropGuard` (1.100)** wraps a value and a closure that runs on drop;
  `DropGuard::dismiss` returns the value without running the closure (its documentation prefers
  it to `mem::forget`). `append_all` below uses it for all-or-nothing updates.
- **`Drop` cannot report failure** (C-DTOR-FAIL) and should not block (C-DTOR-BLOCK): offer an
  explicit `close` or `commit` that returns `Result`, and let `Drop` be the best-effort fallback
  that ignores or logs errors. `BufWriter` is the standard library's example
  (`references/io-fs-process.md`).
- **Mark guard-returning functions `#[must_use]`**: `let _ = lock()` drops the guard at once,
  while `let _guard = lock()` keeps it to the end of the scope.

## Sealed and extension traits, beyond the basics

- **Seal a trait** (C-SEALED) when you must be free to add methods or rely on knowing every
  implementation; the private-supertrait form is in the idioms skill.
- **Seal one method instead of the whole trait** when outsiders should implement the trait but
  neither call nor override a provided method: give that method a parameter whose type lives
  in a private module and a default body. Code outside cannot name the type, so writing the
  method or calling it fails with E0603 (checked with modules standing in for crates on Rust
  1.100.1, where the same privacy rule applies), while your own code calls it.
- **An extension trait** adds methods to a foreign type; callers must import it. Avoid names the
  target type already has: method lookup tries inherent methods before trait methods for each
  receiver type (the Reference, method-call expressions), so a later inherent method of the
  same name and receiver can silently take over the call.

## Conversions

| Trait | Meaning | Rule |
|---|---|---|
| `From<T>` / `Into<T>` | Infallible, value to value | Implement `From`; `Into` comes for free. `?` uses `From` to convert error types |
| `TryFrom<T>` / `TryInto<T>` | Fallible; returns `Result` | The checked replacement for narrowing `as` casts and the natural constructor of a parsed type |
| `FromStr` | Parse from `&str`; enables `str::parse` | Same as `TryFrom<&str>`, with the conventional name |
| `AsRef<T>` / `AsMut<T>` | Cheap reference-to-reference view | No allocation, no failure; use for parameters that only read (`impl AsRef<Path>`) |
| `Borrow<T>` | A view that hashes, compares and orders like the owner | Required by map lookups; the `Borrow` page demands `Eq`, `Ord` and `Hash` agree |
| `as` casts | Numeric conversion that truncates, wraps or saturates silently | Only where the truncation is the intent; `try_from` otherwise (`.claude/rules/rust/security.md`) |

Conversions live on the most specific type (C-CONV-SPECIFIC) and follow the naming of C-CONV:
`as_` is free, `to_` costs, `into_` consumes.

## Error design

- **A library error is a type that implements `std::error::Error`, `Display` and `Debug`, is
  `Send + Sync + 'static`, and is `#[non_exhaustive]` when it may grow**
  (`.claude/rules/rust/error-handling.md`; C-GOOD-ERR). Variants carry the data a caller needs to
  act; the cause goes in `source()` or the message, not both.
- **An enum of kinds** when callers branch on the reason; **a struct with a `kind()` method and
  private details** when the details may change, as `std::io::Error` does.
- **Keep it small**: a `Result<T, E>` is at least as large as `E`, on the success path too.
  `OrderError` below is a few bytes; box a large, rare payload. A size assertion in a test
  keeps it that way.
- **No `String` errors and no `Box<dyn Error>` in a library's public API**: neither can be
  matched. `thiserror` 2 writes the boilerplate for an enum; `anyhow` belongs to applications.

## The example

Built and run on the Rust Playground (stable 1.100.1, debug and release), clean under Clippy
and rustfmt, and under Miri with both aliasing models.

```rust
#![forbid(unsafe_code)]

use std::error::Error;
use std::fmt;
use std::marker::PhantomData;
use std::mem::DropGuard;
use std::num::NonZeroU32;
use std::str::FromStr;

/// A price in ticks. `repr(transparent)` makes the layout that of the `i64` (a guarantee
/// the default representation does not give).
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Price(i64);

/// A quantity that cannot be zero. `Option<Quantity>` is 4 bytes: `NonZeroU32` has a
/// niche, and the `std::option` documentation guarantees it through `repr(transparent)`.
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quantity(NonZeroU32);

impl TryFrom<u32> for Quantity {
    type Error = OrderError;

    fn try_from(raw: u32) -> Result<Self, Self::Error> {
        NonZeroU32::new(raw)
            .map(Quantity)
            .ok_or(OrderError::ZeroQuantity)
    }
}

/// An instrument symbol: 1 to 8 ASCII capitals, checked once when parsed, then trusted.
/// Stored inline, so it is `Copy` and creating one never allocates.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Symbol {
    bytes: [u8; 8],
    len: u8,
}

impl Symbol {
    #[must_use]
    pub fn as_str(&self) -> &str {
        let ascii = self.bytes.get(..usize::from(self.len)).unwrap_or_default();
        // Only `from_str` builds a `Symbol`, and it accepts ASCII capitals only.
        std::str::from_utf8(ascii).expect("a Symbol holds ASCII by construction")
    }
}

impl FromStr for Symbol {
    type Err = OrderError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let valid = (1..=8).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_uppercase());
        if !valid {
            return Err(OrderError::BadSymbol);
        }
        let len = u8::try_from(text.len()).map_err(|_| OrderError::BadSymbol)?;
        let mut bytes = [0; 8];
        bytes
            .get_mut(..text.len())
            .ok_or(OrderError::BadSymbol)?
            .copy_from_slice(text.as_bytes());
        Ok(Self { bytes, len })
    }
}

impl fmt::Debug for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Symbol({})", self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum OrderError {
    ZeroQuantity,
    BadSymbol,
    OutsideBand { price: Price },
}

impl fmt::Display for OrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroQuantity => f.write_str("quantity must be at least 1"),
            Self::BadSymbol => f.write_str("symbol must be 1 to 8 ASCII capitals"),
            Self::OutsideBand { price } => write!(f, "price {} is outside the band", price.0),
        }
    }
}

impl Error for OrderError {}

/// Typestate markers: zero-sized, so the state costs nothing at run time.
pub struct Draft;
pub struct Checked;

/// An order whose checks are recorded in its type: only a `Checked` order can be sent.
pub struct Order<State> {
    symbol: Symbol,
    price: Price,
    quantity: Quantity,
    state: PhantomData<State>,
}

impl Order<Draft> {
    #[must_use]
    pub fn new(symbol: Symbol, price: Price, quantity: Quantity) -> Self {
        Self {
            symbol,
            price,
            quantity,
            state: PhantomData,
        }
    }

    /// Consumes the draft: an order that fails the check cannot be used by mistake.
    pub fn check(self, band: (Price, Price)) -> Result<Order<Checked>, OrderError> {
        if self.price < band.0 || self.price > band.1 {
            return Err(OrderError::OutsideBand { price: self.price });
        }
        Ok(Order {
            symbol: self.symbol,
            price: self.price,
            quantity: self.quantity,
            state: PhantomData,
        })
    }
}

impl Order<Checked> {
    pub fn send(&self, wire: &mut Vec<(Symbol, i64, u32)>) {
        wire.push((self.symbol, self.price.0, self.quantity.0.get()));
    }
}

/// Appends a batch to `book`, all or nothing: the guard truncates on any early return.
fn append_all(book: &mut Vec<Quantity>, batch: &[u32]) -> Result<(), OrderError> {
    let restore_to = book.len();
    let mut guard = DropGuard::new(book, move |book: &mut Vec<Quantity>| {
        book.truncate(restore_to)
    });
    for &raw in batch {
        guard.push(Quantity::try_from(raw)?); // an error drops the guard: rollback
    }
    let _committed = DropGuard::dismiss(guard); // success: keep the changes
    Ok(())
}

fn main() {
    assert_eq!(size_of::<Option<Quantity>>(), 4);
    assert_eq!(size_of::<Order<Draft>>(), size_of::<Order<Checked>>());

    let symbol: Symbol = "ABC".parse().expect("valid symbol");
    assert_eq!(symbol.as_str(), "ABC");
    assert_eq!("abc".parse::<Symbol>(), Err(OrderError::BadSymbol));
    assert_eq!(Quantity::try_from(0), Err(OrderError::ZeroQuantity));

    let quantity = Quantity::try_from(10).expect("non-zero");
    let band = (Price(9_000), Price(11_000));
    let mut wire = Vec::new();
    let order = Order::new(symbol, Price(10_050), quantity)
        .check(band)
        .expect("inside the band");
    order.send(&mut wire);
    assert_eq!(wire, [(symbol, 10_050, 10)]);
    let rejected = Order::new(symbol, Price(20_000), quantity).check(band);
    assert_eq!(
        rejected.err(),
        Some(OrderError::OutsideBand {
            price: Price(20_000)
        })
    );

    let mut book = vec![quantity];
    let failed = append_all(&mut book, &[5, 0, 7]);
    assert_eq!((failed, book.len()), (Err(OrderError::ZeroQuantity), 1)); // rolled back
    let committed = append_all(&mut book, &[5, 7]);
    assert_eq!((committed, book.len()), (Ok(()), 3));
    println!(
        "{}",
        OrderError::OutsideBand {
            price: Price(20_000)
        }
    );
}
```

## On a hot path

- Newtypes, typestate markers and validated `Copy` types cost nothing per message; the checks
  move to the boundary, where they run once.
- A parsed `Symbol` or integer id compares and hashes faster than a `String` and never
  allocates; parse at the edge of the process, not on each use.
- Guards that only restore memory (truncate, reset a flag) are cheap; a guard that logs, flushes
  or takes a lock in `Drop` is a hidden system call or wait at the end of every scope.
- Keep error types small and `Copy` where possible on the hot path, and turn them into rich
  errors (with context strings) off the hot thread.
