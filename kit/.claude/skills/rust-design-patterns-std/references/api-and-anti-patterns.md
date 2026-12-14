# API design checklist and anti-patterns

The official Rust API Guidelines checklist, condensed and annotated for latency-critical code,
then the anti-patterns that show up most in reviews, each with the form that replaces it and
the Clippy lint that catches it where one exists. The kit's always-on naming and signature
rules are in `.claude/rules/rust/coding-style.md`; semver rules for a published crate are in
`.claude/skills/advanced-rust-engineering/references/architecture-and-workspaces.md`.

Sources: rust-lang.github.io/api-guidelines (the checklist and every chapter, read 2026-12-07),
the Clippy lint list for Rust 1.100 (groups and default levels), Clippy runs on the Playground
for the lints marked "on by default", and the `Deref`, `Borrow` and `Rc` pages.

## The API Guidelines checklist, condensed

The guidelines predate edition 2021 in places: C-OBJECT still says "object-safe" (now "dyn
compatible"), C-QUESTION-MARK mentions `try!`, and the consuming-builder example in the
type-safety chapter writes `Box<io::Write + Send>`, a bare trait object that edition 2021 and
later reject; read it as `Box<dyn io::Write + Send>`. The rules themselves still hold.

| Area | Items (IDs as in the checklist) | What matters most for performance-sensitive code |
|---|---|---|
| Naming | C-CASE, C-CONV (`as_`/`to_`/`into_`), C-GETTER, C-ITER, C-ITER-TY, C-FEATURE, C-WORD-ORDER | C-CONV tells the caller the cost: `as_` is free, `to_` does work, `into_` consumes |
| Interoperability | C-COMMON-TRAITS, C-CONV-TRAITS, C-COLLECT (`FromIterator`, `Extend`), C-SERDE, C-SEND-SYNC, C-GOOD-ERR, C-NUM-FMT, C-RW-VALUE | `Extend` lets callers fill a reused buffer; C-RW-VALUE (`R: Read` by value) still accepts `&mut R`, since `&mut R` implements `Read` |
| Macros | C-EVOCATIVE, C-MACRO-ATTR, C-ANYWHERE, C-MACRO-VIS, C-MACRO-TY | |
| Documentation | C-CRATE-DOC, C-EXAMPLE, C-QUESTION-MARK, C-FAILURE (errors, panics, safety), C-LINK, C-METADATA, C-RELNOTES, C-HIDDEN | Document allocation and blocking behaviour next to the errors and panics |
| Predictability | C-SMART-PTR, C-CONV-SPECIFIC, C-METHOD, C-NO-OUT, C-OVERLOAD, C-DEREF, C-CTOR | C-NO-OUT has the exception hot paths need: a function may fill a buffer the caller owns, as `Read::read` does |
| Flexibility | C-INTERMEDIATE, C-CALLER-CONTROL, C-GENERIC, C-OBJECT | C-INTERMEDIATE: return what you computed on the way (a position, a hash) so the caller does not recompute it. C-CALLER-CONTROL: take ownership only when you keep the value, so the caller decides where to copy |
| Type safety | C-NEWTYPE, C-CUSTOM-TYPE (not `bool` or `Option` arguments), C-BITFLAG, C-BUILDER | See `references/patterns-types.md` |
| Dependability | C-VALIDATE, C-DTOR-FAIL, C-DTOR-BLOCK | A destructor that blocks is a hidden wait at the end of a scope |
| Debuggability | C-DEBUG, C-DEBUG-NONEMPTY | Hand-write `Debug` for secrets (`.claude/rules/rust/security.md`) |
| Future proofing | C-SEALED, C-STRUCT-PRIVATE, C-NEWTYPE-HIDE, C-STRUCT-BOUNDS | |
| Necessities | C-STABLE, C-PERMISSIVE | |

Two additions the guidelines do not spell out, both following from C-CALLER-CONTROL and C-NO-OUT:

- **Offer an allocation-free form beside the convenient one** for anything that may be called per
  message: `fn render(&self) -> String` and `fn render_into(&self, out: &mut String)`; `fn
  parse(&str) -> T` that borrows rather than copies.
- **Say in the documentation whether a function allocates, blocks or takes a lock.** The
  signature cannot, and a hot-path caller needs to know.

## Anti-patterns

| Anti-pattern | What goes wrong | Instead | Lint (Clippy 0.1.100) |
|---|---|---|---|
| `.clone()` to get past a borrow error | Copies data to avoid thinking about ownership; often the borrow was legal (two different fields) | Borrow the fields separately, shorten a borrow, or restructure ownership | `redundant_clone` (nursery, off by default) catches some |
| `Deref` to make a wrapper "inherit" methods | Every method of the target, including those that break the wrapper's invariant, is callable on the wrapper | Forward the methods you mean to offer; `AsRef` for read access (C-DEREF) | none |
| Stringly-typed parameters (`side: &str`, `mode: &str`) | Every call can pass a typo; checks repeat on every call; a hot path compares strings | Parse into an `enum` or newtype once at the edge (C-CUSTOM-TYPE) | none |
| `bool` and `Option<bool>` parameters | `send(true, false)` says nothing at the call site | An `enum` per flag | `fn_params_excessive_bools` (pedantic) |
| A graph of `Rc<RefCell<Node>>` | Run-time borrow panics, reference cycles that leak, a pointer chase per edge | An arena: `Vec<Node>` plus integer ids | `rc_buffer`, `rc_mutex` (restriction) cover related shapes |
| `Arc<Mutex<T>>` around state one thread could own | Every access locks; contention under load; deadlocks across locks | One owning thread and messages (`references/low-latency-architecture.md`) | none |
| `Mutex<bool>`, `Mutex<usize>` used as a flag or counter | A lock where one atomic operation would do | `AtomicBool`, `AtomicUsize` (with the ordering argued) | `mutex_atomic`, `mutex_integer` (restriction) |
| `&String`, `&Vec<T>`, `&PathBuf` parameters | Callers with a `&str` or a slice must allocate | `&str`, `&[T]`, `&Path` | `ptr_arg` (style, on by default) |
| `Vec<Box<T>>`, `Box<Vec<T>>` | A second indirection and an allocation per element or per vector | `Vec<T>`; `Box<[T]>` for a fixed slice | `vec_box` (complexity), `box_collection` (perf); both skip exported API by default (`avoid-breaking-exported-api`) |
| One huge enum variant | Every value of the enum is as large as the largest variant, and every move copies it | Box the large payload | `large_enum_variant` (perf, on by default) |
| `collect` only to iterate or count | An allocation and a copy | Keep the iterator; `count`, `any` | `needless_collect` (nursery) |
| `unwrap` and `expect` in a library on input paths | Panics on bad input in someone else's program | Return `Result` (foundation 2) | `unwrap_used`, `expect_used` (restriction) |
| `Result<T, String>` or `Box<dyn Error>` from a library | Callers cannot match on the failure | An error enum (`references/patterns-types.md`) | none |
| Getters and setters for every field of plain data | Boilerplate that hides nothing | Private fields where there is an invariant; public fields on plain data structures inside a crate | none |
| Global mutable state (`static` with a `Mutex`, a singleton) | Tests interfere, initialisation order hides in the code | Create in `main`, pass down | none |

`#![deny(warnings)]` in source is also on most lists of anti-patterns: a new compiler release
that adds a lint breaks the build of every user. The kit's way is to deny warnings in CI with
`CARGO_BUILD_WARNINGS=deny` (Cargo 1.97 or later) or `-D warnings`
(`.claude/brainiac/rust.md`, "Commands").

## The anti-patterns and their replacements, compiled

Each pair below compiles; the DON'T forms are there to be recognised. Built and run on the Rust
Playground (stable 1.100.1, debug and release), clean under default Clippy and rustfmt. Under
Miri the program reports the deliberately leaked `Rc` cycle of part 4 as a memory leak, which
is the point of that part; it has no `unsafe`.

```rust
#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::fmt;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;
use std::str::FromStr;

// ---- 1. A clone to get past the borrow checker, and the borrow that was possible.

#[derive(Default)]
struct Stats {
    count: u64,
    sum: u64,
}

impl Stats {
    fn record(&mut self, value: u64) {
        self.count += 1;
        self.sum += value;
    }
}

#[derive(Default)]
struct Feed {
    buffer: Vec<u64>,
    stats: Stats,
}

impl Feed {
    /// DON'T: copies the whole buffer to avoid "cannot borrow `*self` as mutable".
    fn drain_cloning(&mut self) {
        let buffer = self.buffer.clone();
        for &value in &buffer {
            self.stats.record(value);
        }
        self.buffer.clear();
    }

    /// DO: borrows of two different fields do not conflict inside one body.
    fn drain_borrowing(&mut self) {
        for &value in &self.buffer {
            self.stats.record(value);
        }
        self.buffer.clear();
    }
}

// ---- 2. `Deref` used as inheritance, and an explicit API.

/// DON'T: through `DerefMut`, every `Vec` method, `push` included, bypasses `cap`.
struct CappedDeref {
    items: Vec<u64>,
    cap: usize,
}

impl Deref for CappedDeref {
    type Target = Vec<u64>;

    fn deref(&self) -> &Vec<u64> {
        &self.items
    }
}

impl DerefMut for CappedDeref {
    fn deref_mut(&mut self) -> &mut Vec<u64> {
        &mut self.items
    }
}

/// DO: expose what keeps the invariant; lend a slice for reading.
struct Capped {
    items: Vec<u64>,
    cap: usize,
}

impl Capped {
    fn try_push(&mut self, value: u64) -> Result<(), u64> {
        if self.items.len() == self.cap {
            return Err(value);
        }
        self.items.push(value);
        Ok(())
    }

    fn as_slice(&self) -> &[u64] {
        &self.items
    }
}

// ---- 3. Stringly-typed parameters, and types parsed once at the edge.

/// DON'T: every caller can pass "buy", "BUY", "bid" or "b"; the check runs on each call.
fn notional_stringly(side: &str, qty: u64, price: u64) -> Option<i128> {
    let value = i128::from(qty) * i128::from(price);
    match side {
        "buy" => Some(-value),
        "sell" => Some(value),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Buy,
    Sell,
}

/// The error for text that names no side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct UnknownSide;

impl fmt::Display for UnknownSide {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("side must be `buy` or `sell`")
    }
}

impl std::error::Error for UnknownSide {}

impl FromStr for Side {
    type Err = UnknownSide;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "buy" => Ok(Self::Buy),
            "sell" => Ok(Self::Sell),
            _ => Err(UnknownSide),
        }
    }
}

/// DO: the type says what is allowed; nothing to re-check.
fn notional(side: Side, qty: u64, price: u64) -> i128 {
    let value = i128::from(qty) * i128::from(price);
    match side {
        Side::Buy => -value,
        Side::Sell => value,
    }
}

// ---- 4. A graph of `Rc<RefCell<_>>`, and an arena with indices.

/// DON'T: shared mutable nodes; borrow conflicts become run-time panics and a cycle of
/// `Rc` is never freed.
struct SharedNode {
    value: u64,
    next: Vec<Rc<RefCell<SharedNode>>>,
}

/// DO: one owner (the arena), plain indices as edges, `&mut` access checked at compile time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct NodeId(usize);

#[derive(Default)]
struct Graph {
    values: Vec<u64>,
    edges: Vec<Vec<NodeId>>,
}

impl Graph {
    fn add(&mut self, value: u64) -> NodeId {
        self.values.push(value);
        self.edges.push(Vec::new());
        NodeId(self.values.len() - 1)
    }

    fn link(&mut self, from: NodeId, to: NodeId) {
        if let Some(edges) = self.edges.get_mut(from.0) {
            edges.push(to);
        }
    }

    /// Sum of the values reachable in one step; cycles are harmless.
    fn neighbour_sum(&self, node: NodeId) -> u64 {
        let neighbours = self.edges.get(node.0).map_or(&[][..], Vec::as_slice);
        neighbours
            .iter()
            .filter_map(|id| self.values.get(id.0))
            .sum()
    }
}

fn main() {
    let mut feed = Feed {
        buffer: vec![1, 2, 3],
        ..Feed::default()
    };
    feed.drain_cloning();
    feed.buffer.extend([4, 5]);
    feed.drain_borrowing();
    assert_eq!((feed.stats.count, feed.stats.sum), (5, 15));

    let mut leaky = CappedDeref {
        items: Vec::with_capacity(2),
        cap: 2,
    };
    leaky.extend([1, 2, 3]); // a `Vec` method, reached through `DerefMut`
    assert!(leaky.len() > leaky.cap); // the cap was never consulted
    let mut capped = Capped {
        items: Vec::with_capacity(2),
        cap: 2,
    };
    let pushed = [capped.try_push(1), capped.try_push(2), capped.try_push(3)];
    assert_eq!(pushed, [Ok(()), Ok(()), Err(3)]);
    assert_eq!(capped.as_slice(), [1, 2]);

    assert_eq!(notional_stringly("BUY", 2, 50), None); // a typo is a silent `None`
    let side: Side = "buy".parse().expect("checked once, at the edge");
    assert_eq!(notional(side, 2, 50), -100);
    assert_eq!("bid".parse::<Side>(), Err(UnknownSide));

    let a = Rc::new(RefCell::new(SharedNode {
        value: 1,
        next: Vec::new(),
    }));
    let b = Rc::new(RefCell::new(SharedNode {
        value: 2,
        next: vec![Rc::clone(&a)],
    }));
    a.borrow_mut().next.push(Rc::clone(&b)); // a cycle: neither node is ever freed
    let total: u64 = a.borrow().next.iter().map(|node| node.borrow().value).sum();
    assert_eq!(total, 2);
    assert_eq!(Rc::strong_count(&a), 2);

    let mut graph = Graph::default();
    let (x, y) = (graph.add(1), graph.add(2));
    graph.link(x, y);
    graph.link(y, x); // a cycle of indices costs nothing to free
    assert_eq!((graph.neighbour_sum(x), graph.neighbour_sum(y)), (2, 1));
}
```

What the example shows:

1. **The clone was never needed.** `drain_borrowing` borrows `self.buffer` and `self.stats` at
   the same time: two different fields, which the borrow checker accepts inside one function
   body. The conflict people meet is a method call: `self.record(value)` taking `&mut self`
   while `self.buffer` is borrowed borrows the whole of `self`. Call the method on the field
   (`self.stats.record`), or split the struct.
2. **`Deref` leaks the invariant**: `CappedDeref` cannot stop a caller with `&mut` access from
   pushing past the cap through `Vec`'s methods; `Capped` exposes only what keeps it.
3. **A typo in a string parameter is a silent `None`**; the parsed `Side` makes it impossible
   past the edge.
4. **The `Rc` cycle is never freed** (its strong count stays 2); the arena frees everything at
   once and a cycle of indices costs nothing.

## Reviewing a design for these

- Read the public signatures first: every `String`, `Vec`, `Box`, `Arc` and `&mut` parameter is
  an ownership decision to justify (C-CALLER-CONTROL).
- Search for `.clone()`, `Rc<RefCell`, `Arc<Mutex`, `Deref for` and `static` with interior
  mutability; each needs a reason.
- Run Clippy with `pedantic` and `nursery` once as a review aid, even if the repo does not
  enable them; treat what they find as questions, not as rules (`.claude/rules/rust/coding-style.md`
  says where lint levels belong).
