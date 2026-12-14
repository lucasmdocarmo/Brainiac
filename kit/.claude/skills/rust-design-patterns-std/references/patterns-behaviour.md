# Behavioural patterns in Rust: strategy, visitor, command, observer, state machines, injection

How the classic behavioural patterns are written when there is no inheritance, no garbage
collector and a borrow checker, and what each form costs. Dispatch cost in detail (vtables,
lost inlining, code size) is in
`.claude/skills/advanced-rust-engineering/references/traits-and-type-system.md`; this file is
about choosing the form. Rust 1.100. Sources: the Rust Reference (trait objects, dyn
compatibility), the API Guidelines (C-OBJECT, C-GENERIC), the `std::sync::mpsc` and
`std::mem` pages, and the two programs below.

## The classic catalogue, translated

| Pattern | The usual Rust form | Why |
|---|---|---|
| Strategy | A generic parameter, an `enum`, a trait object, or a closure | See below: chosen by whether the set is open and how hot the call is |
| Template method | A trait with required methods and provided (default) methods | The default method is the template; implementers fill the steps |
| Visitor | An `enum` and `match`; a visitor trait only for long shared traversals | Exhaustive `match` catches a new variant at compile time |
| Command | An `enum` of commands, applied by the owner of the state | Plain data: `Copy`, sendable, loggable, replayable; no allocation |
| Observer | Channels, or a registry of callbacks keyed by a subscription id | No shared mutable subject; unsubscribe is a drop or an id |
| State | An `enum` whose variants hold each state's data; or typestate | `match (state, input)` lists every transition |
| Factory | Associated functions (`new`, `with_...`), `From`/`TryFrom`, an `enum` constructor | No virtual constructor is needed |
| Decorator, adapter | A wrapper type implementing the same trait (`BufReader<R: Read>` is one) | Generic wrappers compose with no indirection |
| Chain of responsibility | A slice of handlers and `iter().find_map(...)` | Ordered, inspectable, no linked handler objects |
| Singleton | A value created in `main` and passed down; `OnceLock` only for true process-wide state | Globals make tests share state (`.claude/rules/rust/testing.md`) |
| Flyweight | Interned ids, `Arc<str>`, or indices into a shared table | Sharing without per-object pointers |

## Strategy: four forms

| Form | Compiled | Call | Allocation | Choose when |
|---|---|---|---|---|
| Generic `fn f<S: Strategy>(s: &S)` | Once per strategy type | Direct, inlinable | None | The strategy is known where the call is written; inner loops |
| `enum` with a `match` | Once | Direct; a branch on the tag | None | A closed set you own; hot paths; values sent between threads |
| `&dyn Strategy` / `Box<dyn Strategy>` | Once | Through the vtable | `Box` allocates once | An open set (plugins, configuration), at a coarse boundary |
| Closure `impl Fn(..)` / `Box<dyn Fn(..)>` | As generic / as `dyn` | As generic / as `dyn` | As generic / as `dyn` | A one-method strategy |

- A generic with a `?Sized` bound (`fn total<M: FeeModel + ?Sized>(m: &M)`) accepts both a
  concrete type and a `&dyn FeeModel`, so one function serves both sides of the choice; the
  program below calls it with a `Box<dyn FeeModel>`.
- A trait meant for `dyn` use must be dyn compatible (the Reference's current term for what
  C-OBJECT calls "object safe"): for example, no generic method and no method returning `Self`,
  unless that method has `where Self: Sized`. The full list is in the Reference's trait chapter.
- On a hot path the rule is `.claude/rules/rust/hot-path.md`: no `dyn` call in a tight loop when the
  set of types is known; measure before converting either way.

## Visitor or `enum` + `match`

- **Default to the `enum`.** Each operation is a function with one exhaustive `match`; adding an
  operation touches one place, adding a variant is a compile error at every `match` that must
  handle it (for your own enums; `#[non_exhaustive]` forces a wildcard only on other crates).
- **A visitor trait pays off when the traversal is long and written once** and many passes
  override a few hooks each: the shape of `syn`'s `Visit` traits, or serde's `Visitor`, which
  lets a data format drive a type's deserialisation (double dispatch between two open sets).
- **The trade is the expression problem**: an `enum` makes new operations cheap and new
  variants expensive; trait objects make new types cheap and new operations expensive. Pick by
  which one your code adds more often.

## Command and undo

Commands as an `enum` are data: they can be queued, logged, replayed after a crash and sent to
the thread that owns the state. Applying one returns its inverse, so undo is a stack of
inverses, and no command needs to hold a reference to the state it changes. A
`Box<dyn FnOnce(&mut State)>` command also works, but each one is an allocation and cannot be
inspected, logged or compared.

## Observer, and why lifetimes push it toward ownership

The textbook form, a subject holding references to observers and calling them on change, meets
three problems in Rust: observers that borrow the subject cannot be stored in it (lifetimes), a
callback that changes the subject while it is iterating its observers is a borrow conflict
(at compile time, or a `RefCell` panic at run time), and `Rc<RefCell<Observer>>` lists leak
when an observer also holds the subject.

The forms that work:

- **Channels**: each subscriber owns a `Receiver`; the publisher keeps the senders and drops the
  ones whose receiver is gone. Unsubscribing is dropping the receiver. A bounded channel with
  `try_send` lets the publisher count, rather than wait for, a slow subscriber. This is the
  program below.
- **A callback registry keyed by id**: `subscribe` returns a `SubscriptionId`; `unsubscribe`
  takes it. Callbacks receive the event by reference and change nothing in the registry while
  it is being iterated: queue follow-up work and apply it after the loop.
- **Deferred events**: mutate the state, collect events into a `Vec` kept for reuse, then
  deliver them after the mutation finishes. No observer ever sees a half-updated subject.

## State machines as enums

- **Each variant holds only the data valid in that state**: no `Option` fields that are
  "always `Some` when connected".
- **`match (state, input)` with every pair listed or deliberately ignored**; guards (`if
  attempt < 3`) express conditions. A wildcard arm should mean "ignored input", never "any
  other state".
- **Transitions by value** (`fn on(self, input) -> Self`) are natural when the state is `Copy`.
  For a state that owns data, inside a `&mut self` method, take it out with
  `std::mem::replace(&mut self.state, State::Closed)` (or `mem::take` when the type implements
  `Default`), compute the next state, and put it back; the borrow checker then never sees two
  owners.
- **Typestate** (`references/patterns-types.md`) is the compile-time version, for states the
  code knows statically; an `enum` is the run-time version, for states driven by input.

## Dependency injection for tests

- **Make the dependency a parameter**: a generic `C: Clock` (zero cost, one copy per type), a
  `&dyn Clock` (one copy, an indirect call), or a function pointer for a single operation.
  Generic is the default for code on a hot path; `dyn` where compile time or binary size
  matters more.
- **A fake with real behaviour beats a mock with scripted calls** (`.claude/rules/rust/testing.md`):
  the `FakeClock` below moves only when the test tells it to, which makes a rate limiter
  testable without sleeping.
- **No hidden globals in logic**: a `static` configuration or clock read inside a function makes
  every test that touches it share state. Read globals at the edge, pass values in.

## Example 1: strategy, visitor, command

Built and run on the Rust Playground (stable 1.100.1, debug and release), clean under Clippy
and rustfmt; it has no `unsafe`.

```rust
#![forbid(unsafe_code)]

use std::collections::HashMap;

// ---- Strategy: a trait as the seam, chosen statically, dynamically, or as an enum.

trait FeeModel {
    fn fee(&self, notional: u64) -> u64;
}

struct Flat(u64);
struct BasisPoints(u64);

impl FeeModel for Flat {
    fn fee(&self, _notional: u64) -> u64 {
        self.0
    }
}

impl FeeModel for BasisPoints {
    fn fee(&self, notional: u64) -> u64 {
        notional.saturating_mul(self.0) / 10_000
    }
}

/// One compiled copy per model type; the call can be inlined into the loop.
fn total_static<M: FeeModel + ?Sized>(model: &M, fills: &[u64]) -> u64 {
    fills.iter().map(|&notional| model.fee(notional)).sum()
}

/// One compiled copy for every model; each call goes through the vtable.
fn total_dyn(model: &dyn FeeModel, fills: &[u64]) -> u64 {
    fills.iter().map(|&notional| model.fee(notional)).sum()
}

/// A closed set: no allocation, no vtable, and a new variant is a compile error
/// at every `match` that has to handle it.
#[derive(Clone, Copy)]
enum Fee {
    Flat(u64),
    BasisPoints(u64),
}

impl Fee {
    fn fee(self, notional: u64) -> u64 {
        match self {
            Self::Flat(amount) => amount,
            Self::BasisPoints(bps) => notional.saturating_mul(bps) / 10_000,
        }
    }
}

// ---- Visitor versus `enum` + `match`.

enum Expr {
    Num(i64),
    Add(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
}

/// The default: each operation is a function with one exhaustive `match`.
fn eval(expr: &Expr) -> Option<i64> {
    match expr {
        Expr::Num(n) => Some(*n),
        Expr::Add(a, b) => eval(a)?.checked_add(eval(b)?),
        Expr::Mul(a, b) => eval(a)?.checked_mul(eval(b)?),
    }
}

/// A visitor earns its place when the walk is long and written once, and many passes
/// override a few hooks each (the shape of `syn::visit` or `serde::de::Visitor`).
trait Visitor {
    fn number(&mut self, _n: i64) {}
    fn operator(&mut self, _symbol: char) {}
}

fn walk(expr: &Expr, visitor: &mut impl Visitor) {
    match expr {
        Expr::Num(n) => visitor.number(*n),
        Expr::Add(a, b) | Expr::Mul(a, b) => {
            walk(a, visitor);
            visitor.operator(if matches!(expr, Expr::Add(..)) {
                '+'
            } else {
                '*'
            });
            walk(b, visitor);
        }
    }
}

#[derive(Default)]
struct Infix(String);

impl Visitor for Infix {
    fn number(&mut self, n: i64) {
        self.0.push_str(&n.to_string());
    }

    fn operator(&mut self, symbol: char) {
        self.0.push(symbol);
    }
}

// ---- Command: requests as values, each returning its inverse for undo.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    Place { id: u64, qty: u64 },
    Cancel { id: u64 },
    Amend { id: u64, qty: u64 },
}

#[derive(Default)]
struct Book {
    resting: HashMap<u64, u64>,
}

impl Book {
    /// Applies `command` and returns the command that undoes it, or `None` if it did nothing.
    fn apply(&mut self, command: Command) -> Option<Command> {
        match command {
            Command::Place { id, qty } => match self.resting.insert(id, qty) {
                None => Some(Command::Cancel { id }),
                Some(previous) => Some(Command::Amend { id, qty: previous }),
            },
            Command::Cancel { id } => self
                .resting
                .remove(&id)
                .map(|qty| Command::Place { id, qty }),
            Command::Amend { id, qty } => {
                let slot = self.resting.get_mut(&id)?;
                let previous = std::mem::replace(slot, qty);
                Some(Command::Amend { id, qty: previous })
            }
        }
    }
}

fn main() {
    let fills = [10_000, 25_000, 40_000];
    let flat = Flat(2);
    let bps = BasisPoints(5);
    assert_eq!(total_static(&flat, &fills), 6);
    assert_eq!(total_dyn(&bps, &fills), 5 + 12 + 20);
    // Chosen at run time, e.g. from configuration: `Box<dyn>` or the enum.
    let chosen: Box<dyn FeeModel> = if fills.len() > 2 {
        Box::new(bps)
    } else {
        Box::new(flat)
    };
    assert_eq!(total_static(chosen.as_ref(), &fills), 37);
    let as_enum = [Fee::Flat(2), Fee::BasisPoints(5)];
    let totals: Vec<u64> = as_enum
        .iter()
        .map(|fee| fills.iter().map(|&n| fee.fee(n)).sum())
        .collect();
    assert_eq!(totals, [6, 37]);

    let expr = Expr::Add(
        Box::new(Expr::Num(2)),
        Box::new(Expr::Mul(Box::new(Expr::Num(3)), Box::new(Expr::Num(4)))),
    );
    assert_eq!(eval(&expr), Some(14));
    let mut infix = Infix::default();
    walk(&expr, &mut infix);
    assert_eq!(infix.0, "2+3*4");

    let mut book = Book::default();
    let mut undo = Vec::new();
    for command in [
        Command::Place { id: 1, qty: 100 },
        Command::Amend { id: 1, qty: 60 },
        Command::Place { id: 2, qty: 5 },
        Command::Cancel { id: 9 }, // unknown: nothing to undo
    ] {
        undo.extend(book.apply(command));
    }
    assert_eq!(undo.len(), 3);
    while let Some(inverse) = undo.pop() {
        book.apply(inverse);
    }
    assert!(book.resting.is_empty());
}
```

## Example 2: observer, state machine, injected clock

Same checks as example 1.

```rust
#![forbid(unsafe_code)]

use std::cell::Cell;
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::time::Instant;

// ---- Observer without shared ownership: subscribers own a receiving end.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Event {
    Trade { price: u64 },
    Halt,
}

/// Publishes to every live subscriber. A subscriber leaves by dropping its `Receiver`;
/// the publisher notices on the next send. A slow subscriber loses events, counted.
#[derive(Default)]
struct Publisher {
    subscribers: Vec<SyncSender<Event>>,
    lost: u64,
}

impl Publisher {
    fn subscribe(&mut self, slots: usize) -> Receiver<Event> {
        let (sender, receiver) = mpsc::sync_channel(slots);
        self.subscribers.push(sender);
        receiver
    }

    fn publish(&mut self, event: Event) {
        let mut lost = 0;
        self.subscribers
            .retain(|subscriber| match subscriber.try_send(event) {
                Ok(()) => true,
                Err(TrySendError::Full(_)) => {
                    lost += 1;
                    true
                }
                Err(TrySendError::Disconnected(_)) => false,
            });
        self.lost += lost;
    }
}

// ---- A state machine as an enum: each state holds only the data valid in it.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Session {
    Idle,
    Connecting { attempt: u32 },
    Live { next_seq: u64 },
    Closed,
}

#[derive(Debug, Clone, Copy)]
enum Input {
    Connect,
    Connected,
    Failed,
    Message { seq: u64 },
}

impl Session {
    /// Every (state, input) pair is listed or deliberately ignored.
    fn on(self, input: Input) -> Self {
        match (self, input) {
            (Self::Idle, Input::Connect) => Self::Connecting { attempt: 1 },
            (Self::Connecting { .. }, Input::Connected) => Self::Live { next_seq: 1 },
            (Self::Connecting { attempt }, Input::Failed) if attempt < 3 => Self::Connecting {
                attempt: attempt + 1,
            },
            (Self::Connecting { .. }, Input::Failed) => Self::Closed,
            (Self::Live { next_seq }, Input::Message { seq }) if seq == next_seq => {
                Self::Live { next_seq: seq + 1 }
            }
            (Self::Live { .. }, Input::Message { .. }) => Self::Closed, // a gap
            (state, _) => state, // inputs that mean nothing in this state
        }
    }
}

// ---- Dependency injection for tests: the clock is a parameter, not a global.

trait Clock {
    fn now_ns(&self) -> u64;
}

struct MonotonicClock(Instant);

impl Clock for MonotonicClock {
    fn now_ns(&self) -> u64 {
        u64::try_from(self.0.elapsed().as_nanos()).unwrap_or(u64::MAX)
    }
}

/// A test clock that moves only when told to.
#[derive(Default)]
struct FakeClock(Cell<u64>);

impl Clock for FakeClock {
    fn now_ns(&self) -> u64 {
        self.0.get()
    }
}

/// Allows `limit` actions per window. Generic over the clock: no `dyn`, no global.
struct RateLimiter<C: Clock> {
    clock: C,
    window_ns: u64,
    limit: u32,
    window_start: u64,
    used: u32,
}

impl<C: Clock> RateLimiter<C> {
    fn new(clock: C, window_ns: u64, limit: u32) -> Self {
        let window_start = clock.now_ns();
        Self {
            clock,
            window_ns,
            limit,
            window_start,
            used: 0,
        }
    }

    fn try_acquire(&mut self) -> bool {
        let now = self.clock.now_ns();
        if now.saturating_sub(self.window_start) >= self.window_ns {
            self.window_start = now;
            self.used = 0;
        }
        if self.used < self.limit {
            self.used += 1;
            true
        } else {
            false
        }
    }
}

fn main() {
    let mut publisher = Publisher::default();
    let fast = publisher.subscribe(8);
    let slow = publisher.subscribe(1);
    for price in [100, 101] {
        publisher.publish(Event::Trade { price });
    }
    drop(slow); // unsubscribes
    publisher.publish(Event::Halt);
    assert_eq!(publisher.subscribers.len(), 1);
    assert_eq!(publisher.lost, 1); // the slow subscriber had one slot
    let seen: Vec<Event> = fast.try_iter().collect();
    assert_eq!(seen.last(), Some(&Event::Halt));
    assert_eq!(seen.len(), 3);

    let inputs = [
        Input::Connect,
        Input::Failed,
        Input::Connected,
        Input::Message { seq: 1 },
    ];
    let state = inputs
        .iter()
        .fold(Session::Idle, |state, &input| state.on(input));
    assert_eq!(state, Session::Live { next_seq: 2 });
    assert_eq!(state.on(Input::Message { seq: 5 }), Session::Closed);

    let mut limiter = RateLimiter::new(FakeClock::default(), 1_000, 2);
    let granted = [
        limiter.try_acquire(),
        limiter.try_acquire(),
        limiter.try_acquire(),
    ];
    assert_eq!(granted, [true, true, false]);
    limiter.clock.0.set(1_000); // advance the fake clock by one window
    let after_window = limiter.try_acquire();
    assert!(after_window);

    let mut real = RateLimiter::new(MonotonicClock(Instant::now()), 1_000_000_000, 1);
    let first = real.try_acquire();
    assert!(first);
}
```

## On a hot path

- **Strategy**: generic or `enum`; a `dyn` call per message only at a coarse boundary, and
  never a `Box<dyn ...>` built per message.
- **Commands and events are small `Copy` enums** passed through preallocated queues; check their
  size with a compile-time assertion (`references/low-latency-architecture.md` does).
- **Observers do not run on the publishing thread**: the publisher's cost is one `try_send` per
  subscriber, and a slow subscriber costs it nothing but a counted loss.
- **State machines are a `match` on a small enum**: no allocation, and the compiler checks that
  every transition was considered.
