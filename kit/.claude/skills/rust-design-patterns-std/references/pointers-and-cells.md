# Smart pointers and interior mutability: layout and cost

What `Box`, `Rc`, `Arc`, `Weak` and the cell types are in memory, what each operation costs,
and which one a design should reach for. The basics (when to use which, `Drop`, cycles) are in
`.claude/skills/rust-idioms/references/ownership.md`, and the cost ranking of interior
mutability in `.claude/skills/advanced-rust-engineering/references/ownership-and-lifetimes.md`;
this file adds the mechanism behind each cost, in Rust 1.100.

Sources: the pages of `Box`, `std::rc`, `Arc`, `std::cell` and `std::option`
("Representation"), the Reference's type-layout chapter, and the 1.100.1 source of
`alloc/src/rc.rs` and `alloc/src/sync.rs`.

## What each one is

| Type | On the stack | On the heap | Clone | Drop |
|---|---|---|---|---|
| `Box<T>` | One pointer; two for `Box<[T]>`, `Box<str>`, `Box<dyn Trait>` | `T` | Allocates and clones `T` | Drops `T`, frees |
| `Rc<T>` | One pointer (two for unsized `T`) | Strong count, weak count, `T` (`RcInner`: two `Cell<usize>`) | Increments a plain counter | Decrements; drops `T` at zero strong, frees at zero weak |
| `Arc<T>` | The same | Strong and weak counts as atomics, then `T` (`ArcInner`) | One atomic increment (`Relaxed`) | Atomic decrement (`Release`); the last one adds an `Acquire` fence, then drops |
| `Weak<T>` | One pointer | Shares the `Rc`/`Arc` block | Increments the weak count | Decrements it |
| `Cell<T>` | `T` itself, inline | none | `T: Copy` | `T`'s drop |
| `RefCell<T>` | `T` and a borrow counter, inline | none | | |
| `OnceCell<T>`, `LazyCell<T, F>` | `T` (or the function) inline | none | | |

Facts behind the table, and what is guaranteed:

- **`Option<Box<T>>`, `Option<&T>` and `Option<NonNull<T>>` are guaranteed the size of the
  pointer** (`std::option`, "Representation", for sized `T` and the global allocator). A pointer
  to an unsized type is guaranteed only to be at least as large as a thin pointer; the
  Reference adds that all such pointers are "currently" twice the size of `usize`.
- **`Arc`'s documentation states the cost**: unlike `Rc`, it uses atomic operations, which "are
  more expensive than ordinary memory accesses". When threads clone and drop the same `Arc`, the
  counter's cache line moves between their cores on every operation; that, not the instruction,
  is what hurts on a hot path (`.claude/rules/rust/hot-path.md`).
- **A count past `isize::MAX` aborts the process** (`Arc::clone` in the 1.100.1 source; only
  reachable by leaking clones with `mem::forget`).
- **`Weak::upgrade` is a compare-and-swap loop** on the strong count (`try_update` in the
  source), more than a plain increment.
- **`Rc` and `Arc` put the counts in the same allocation as the value**, so `Rc::new(x)` is one
  allocation, and `Rc::from(vec)`, `Arc::<str>::from(string)` copy the data into a new block.
- **`Arc<T>` is `Send` and `Sync` only when `T` is both** (its documentation): an `Arc` around a
  non-thread-safe type does not make it shareable.

## Choosing

1. **One owner**: a plain value or `Box`. Move it; lend `&T` and `&mut T`.
2. **One owner, many readers for a while**: borrow. Scoped threads (`std::thread::scope`, 1.63)
   lend `&T` across threads without `Arc`.
3. **Shared ownership on one thread**: `Rc`, with `Weak` for back-edges.
4. **Shared ownership across threads, read-mostly**: `Arc<T>` cloned once per consumer at
   set-up, not per message. To change it, publish a new `Arc` (copy-on-write with
   `Arc::make_mut`), or use a swap-able cell (`arc-swap`, named in the advanced skill's table).
5. **Shared and mutated across threads**: `Arc<Mutex<T>>` or `Arc<RwLock<T>>` only after
   asking whether one thread can own the state and receive messages instead
   (`references/low-latency-architecture.md`).
6. **A graph**: an arena (`Vec<Node>` plus integer ids), not `Rc<RefCell<Node>>`
   (`references/api-and-anti-patterns.md`).

## Interior mutability, from the mechanism

- **`Cell<T>` moves values in and out** (the `std::cell` page): `get` (needs `T: Copy`), `set`,
  `replace`, `take`. No reference into the cell is ever handed out, so no run-time check is
  needed. It is the right tool for counters and flags behind `&self` on one thread.
- **`RefCell<T>` keeps a borrow counter** and checks it on every `borrow` and `borrow_mut`; a
  conflict panics, `try_borrow` and `try_borrow_mut` return `Err` instead. The guards `Ref` and
  `RefMut` hold the borrow until they drop, which is later than people expect when a guard is
  kept in a variable or a temporary lives to the end of a statement.
- **`OnceCell<T>` is set once and then read through `&T`**; `LazyCell<T, F>` runs its
  function on first access. Their thread-safe counterparts are `OnceLock` (1.70) and `LazyLock`
  (1.80) (`references/time-threads-sync.md`).
- **None of these is `Sync`.** Across threads the equivalents are atomics, `Mutex`, `RwLock`,
  `OnceLock` and `LazyLock`.

## The example

Built and run on the Rust Playground (stable 1.100.1), clean under Clippy and rustfmt; it has
no `unsafe` and was also run under Miri.

```rust
#![forbid(unsafe_code)]

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// Settings shared by many readers and replaced by one writer.
#[derive(Clone, Debug, PartialEq)]
struct Limits {
    max_order_qty: u64,
    symbols: Vec<String>,
}

/// A node that owns its children and points back at its parent without owning it.
struct Node {
    name: &'static str,
    parent: Weak<Node>,
    children: RefCell<Vec<Rc<Node>>>,
}

/// Counts lookups through `&self` and caches a derived value on first use.
struct Instrument {
    symbol: String,
    lookups: Cell<u64>,
    display: OnceCell<String>,
}

impl Instrument {
    fn display(&self) -> &str {
        self.lookups.set(self.lookups.get() + 1);
        self.display.get_or_init(|| format!("[{}]", self.symbol))
    }
}

fn main() {
    // `Option<Box<T>>` is guaranteed to be the size of the box (the null-pointer niche).
    assert_eq!(size_of::<Option<Box<u64>>>(), size_of::<Box<u64>>());
    // Pointers to slices, `str` and trait objects carry a length or a vtable pointer;
    // twice a `usize` today, which the Reference does not promise.
    println!(
        "Box<u64> {}, Box<str> {}, Arc<[u8]> {}, Box<dyn Fn()> {}, String {}",
        size_of::<Box<u64>>(),
        size_of::<Box<str>>(),
        size_of::<Arc<[u8]>>(),
        size_of::<Box<dyn Fn()>>(),
        size_of::<String>(),
    );

    // Copy-on-write with `Arc::make_mut`: a writer that holds the only reference changes
    // the value in place; while readers still hold the old one, it is cloned first.
    let mut live = Arc::new(Limits {
        max_order_qty: 100,
        symbols: vec!["ABC".into()],
    });
    let reader = Arc::clone(&live);
    Arc::make_mut(&mut live).max_order_qty = 500;
    assert!(!Arc::ptr_eq(&live, &reader));
    assert_eq!(reader.max_order_qty, 100); // the reader's snapshot did not change
    drop(reader);
    let before = Arc::as_ptr(&live);
    Arc::make_mut(&mut live).symbols.push("XYZ".into());
    assert_eq!(Arc::as_ptr(&live), before); // sole owner: changed in place
    let symbols = Arc::into_inner(live).map(|limits| limits.symbols.len());
    assert_eq!(symbols, Some(2));

    // A tree with `Weak` parent links: no cycle of strong counts, so it is freed.
    let root = Rc::new(Node {
        name: "root",
        parent: Weak::new(),
        children: RefCell::new(Vec::new()),
    });
    let leaf = Rc::new(Node {
        name: "leaf",
        parent: Rc::downgrade(&root),
        children: RefCell::new(Vec::new()),
    });
    root.children.borrow_mut().push(Rc::clone(&leaf));
    assert_eq!(
        leaf.parent.upgrade().map(|parent| parent.name),
        Some("root")
    );
    assert_eq!((Rc::strong_count(&root), Rc::weak_count(&root)), (1, 1));
    assert_eq!(root.children.borrow().len(), 1);
    drop(root);
    assert!(leaf.parent.upgrade().is_none()); // the parent is gone; the link says so

    // `RefCell` checks borrows at run time; `try_borrow_mut` reports a conflict as `Err`.
    let log = RefCell::new(Vec::<u32>::new());
    {
        let reading = log.borrow();
        assert!(log.try_borrow_mut().is_err());
        assert!(reading.is_empty());
    }
    log.borrow_mut().push(7);
    assert_eq!(log.into_inner(), [7]);

    // `Cell` and `OnceCell` change state behind `&self` without run-time borrow checks.
    let instrument = Instrument {
        symbol: "ABC".into(),
        lookups: Cell::new(0),
        display: OnceCell::new(),
    };
    let shown = [instrument.display().len(), instrument.display().len()];
    assert_eq!(shown, [5, 5]);
    assert_eq!(instrument.lookups.get(), 2);
}
```

It prints `Box<u64> 8, Box<str> 16, Arc<[u8]> 16, Box<dyn Fn()> 16, String 24` on the
Playground's x86-64 target: a measurement of today's layout, not a promise.

## `Arc::make_mut` and its relatives

- `Arc::make_mut` (1.4) clones the value only when other `Arc`s exist; with only `Weak`s left
  it dissociates them instead of cloning (its documentation). `Arc::get_mut` returns `None`
  rather than cloning.
- `Arc::into_inner` (1.70) returns the value if this was the last strong reference, and is the
  race-free way to take it back when several threads drop their clones at the same time;
  `Arc::try_unwrap` can fail for all of them. `Arc::unwrap_or_clone` (1.76) clones only when
  shared.
- `Rc::new_cyclic` and `Arc::new_cyclic` (1.60) build a value that holds a `Weak` to itself.

## On a hot path

- **Clone `Arc`s at set-up, not per message**; pass `&T` down the call chain. An `Arc` handed
  to each worker once costs nothing per message afterwards.
- **No `Rc`/`Arc` allocation per message**: each `Rc::new`, `Arc::new` or `Box::new` is an
  allocator call. Pool or reuse the value, or pass it by value through a preallocated queue.
- **A `RefCell` check is a counter compare and a branch**; the larger cost is the design that
  needs it. A conflict that only shows up under load is a panic in production: restructure so
  the borrow checker proves it instead.
- **Measure contention on shared counts** with `perf c2c` (cache-line sharing) and the
  allocation rate with a counting allocator
  (`.claude/skills/rust-memory-allocators/references/hidden-allocations.md`).
