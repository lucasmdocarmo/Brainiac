# Domain 1 — Ownership, Borrows, Lifetimes

Read this for any compile error involving `&`, `'a`, `move`, or drop order, and
before designing any API that hands out references.

## The model in one paragraph

A lifetime is not a duration; it is a **region of code** — a set of program points
where a reference must remain valid. The borrow checker infers the smallest region
that covers every use of the reference (non-lexical lifetimes, NLL), then checks
that no conflicting access occurs inside that region. "Conflicting" means: one
exclusive borrow (`&mut`) and any other access, or a move while any borrow lives.
Lifetimes are erased before codegen; they cost nothing at runtime. They are a proof
obligation, not a mechanism.

## Borrow-error taxonomy and the fix

| Error | Real cause | The restructuring that fixes it |
| --- | --- | --- |
| E0499 `cannot borrow ... as mutable more than once at a time` | Two `&mut` regions overlap | Split the data (`split_at_mut`, disjoint fields, index-based access), or sequence the regions |
| E0502 `cannot borrow ... as mutable because it is also borrowed as immutable` | A shared borrow's region extends past the mutation | Shorten the shared region: bind the derived value (`let n = v.len();`) before mutating |
| E0597 `... does not live long enough` | A reference outlives its referent's scope | Move ownership outward (hoist the owner), or return an owned value / index / handle instead |
| E0507 `cannot move out of ... which is behind a shared reference` | Moving from behind `&` | `std::mem::take`, `std::mem::replace`, `Option::take`, or clone with a stated cost |
| E0373 `closure may outlive the current function, but it borrows ...` | Closure captured by reference but stored or returned beyond the frame | `move` the capture, or make the captured data `Arc` |
| `E0499`/`E0502` in a loop over `self` | Method call takes `&mut self` while an iterator borrows `self` | Collect the indices first, or restructure into a free function taking disjoint `&mut` fields |
| `implementation of Fn is not general enough` | An HRTB (`for<'a>`) is required but the closure was inferred for one concrete lifetime | Write the closure where the `for<'a>` bound is the expected type: directly as the argument, or through an identity function that carries the bound |

The messages are those of rustc 1.100; the error codes are stable, the wording can
change between releases.

The pattern behind almost all of them: **the shape of the borrow does not match the
shape of the ownership.** Fix the ownership graph; do not paper over it with
`clone()`, `Rc<RefCell<_>>`, or `unsafe`. Each of those is legitimate — `Rc<RefCell>`
for genuine shared mutable graph structure with single-threaded access, clone when
the data is small and the alternative is contortion — but each is a decision with a
cost that must be stated.

## NLL regions, visually

```
let mut v = vec![1, 2, 3];
let first = &v[0];        ┐  shared region of v starts
println!("{first}");      ┘  last use: region ends here, not at end of scope
v.push(4);                   exclusive access is fine now
```

Before NLL (lexical borrows) this failed. NLL has been on since Rust 1.31 for edition
2018 and since 1.36 for edition 2015. The current checker ends the region at the last
use. Its planned successor, Polonius, accepts more programs (for example a reference
returned from one `match` arm while another arm mutates the same data); it is not
stable in Rust 1.100 and exists only behind the nightly flag `-Zpolonius`. When an
error insists a borrow lives longer than the last visible
use, the usual culprit is a destructor: a value with a `Drop` impl is used at its
drop point, extending the region to end of scope.

## Variance

Variance decides whether `&'long T` can substitute where `&'short T` is expected.

| Position | Variance in `'a` | Consequence |
| --- | --- | --- |
| `&'a T` | covariant | A longer-lived reference is usable as a shorter-lived one |
| `&'a mut T` | covariant in `'a`, **invariant in `T`** | `&mut Vec<&'long str>` is not a `&mut Vec<&'short str>` — writing through it would smuggle a short reference into a long slot |
| `Cell<T>`, `RefCell<T>`, `UnsafeCell<T>` | invariant in `T` | Interior mutability means reads and writes both happen: neither direction is safe |
| `fn(T) -> U` | contravariant in `T`, covariant in `U` | A function accepting a more general argument can stand in for one accepting a specific one |
| `PhantomData<T>` | covariant in `T` | The lever for making a raw-pointer wrapper correctly variant or invariant: pick the `T` (`&'a U`, `*mut U`, `fn(U)`) whose variance you need |

Invariance is the reason most "why won't this compile, both are `&mut`" questions
fail. Name it explicitly when it is the cause.

## Elision rules

Three rules for function signatures (the same rules apply to `fn` pointer types and
to `Fn`/`FnMut`/`FnOnce` bounds):

1. Each elided input lifetime gets its own parameter.
2. If there is exactly one input lifetime (elided or written), it is assigned to all
   elided outputs.
3. If the receiver is `&self` or `&mut self`, its lifetime is assigned to all elided
   outputs.

When a signature is ambiguous under these rules, the compiler demands annotation.
The lesson to teach: elision is sugar over the same regions; writing `'a` explicitly
never changes behavior, only readability.

## HRTB — higher-ranked trait bounds

`for<'a> F: Fn(&'a str) -> &'a str` says the closure works for *every* lifetime, not
some specific one. Needed whenever a callback receives a reference the caller
produces at each invocation — parsers, visitors, middleware. When an error says
"implementation is not general enough," the inference picked one concrete region and
the bound demands all of them.

## Drop order and its hazards

- Locals drop in **reverse declaration order**; struct fields drop in **declaration
  order**; tuple and array elements first to last (Rust Reference, "Destructors").
  `Vec` makes no such promise: its documentation says it does not guarantee the order
  in which elements are dropped, and that the order has changed before.
- Temporaries in a statement drop at the end of that statement: in
  `let x = mutex.lock().unwrap().field;` the guard is a temporary that drops at the
  semicolon (fine). The condition of a plain `if` or `while` is its own temporary
  scope, so in `if mutex.lock().unwrap().flag { ... }` the guard is gone before the
  body runs. The scrutinee of `match` and of `if let` is not: in
  `match mutex.lock().unwrap().flag { ... }` and
  `if let Some(x) = mutex.lock().unwrap().get() { ... }` the guard lives for the whole
  body, and locking the same mutex inside it deadlocks or panics.
- Edition 2024 narrowed two scopes: temporaries of an `if let` scrutinee drop before
  the `else` block (they still live through the `if let` body), and temporaries in the
  tail expression of a block drop before the block's local variables.
- `let _ = mutex.lock();` drops the guard at the end of that statement, because `_`
  binds nothing. `let _guard = mutex.lock();` holds it to end of scope. For std lock
  guards the first form is a compile error (lint `let_underscore_lock`, deny by
  default). `let _ = existing_variable;` does not move or drop the variable.
- `Drop::drop` cannot be called explicitly (E0040); `std::mem::drop` moves the value
  in and lets it fall out of scope.
- A type with `Drop` cannot have its fields moved out individually (E0509) — use
  `Option` + `take`, or `ManuallyDrop`.

Deterministic destruction is the property Rust shares with C++ RAII; the difference
is that move-out is tracked, so there is no moved-from-but-still-droppable state to
guard against.

## Self-referential structs and `Pin`

A struct holding a pointer into its own buffer breaks under a move, because a move
in Rust is a bitwise copy the compiler may perform freely. The options:

1. **Don't.** Store an index or offset instead of a pointer. This is the right answer
   in most cases and costs one add.
2. **`Pin<Box<T>>` with `!Unpin`.** Guarantees the value never moves again after
   pinning. The mechanism async uses: the future of an `async fn` or `async` block may
   hold references to its own locals across `await` points, so the compiler makes it
   `!Unpin` and it must be pinned before polling.
3. **Arena + indices.** Allocate all nodes in an arena, reference by `u32` index.
   Cache-friendly and borrow-checker-friendly; the standard answer for graphs and
   trees in hot code.

```
Before pin:                     After a move (unsound):
 +-----------------+             +-----------------+
 | buf: [u8; 32]   |<--+         | buf: [u8; 32]   |     the pointer still
 | ptr: *const u8  |---+         | ptr: *const u8  |---> aims at the old
 +-----------------+             +-----------------+     address, now garbage
```

`PhantomPinned` makes a type `!Unpin`; `Pin::new_unchecked` is the unsafe promise
that the pointee will not be moved again until it is dropped.

## `PhantomData`

Tells the compiler about ownership and variance the type system cannot see:

- `PhantomData<T>` — "owns a `T`" for drop-check and variance.
- `PhantomData<&'a T>` — covariant in `'a`, borrows for `'a`.
- `PhantomData<*mut T>` — invariant, and `!Send`/`!Sync`.
- `PhantomData<fn() -> T>` — covariant in `T` without claiming ownership; the usual
  choice for typestate markers.

Reach for it whenever wrapping a raw pointer, an FFI handle, or building typestate.

## Interior mutability, ranked by cost

| Type | Cost | Use when |
| --- | --- | --- |
| `Cell<T>` | No runtime check; values move in and out whole (`get` needs `T: Copy`; `set`, `replace`, `take` do not) | Single-threaded, small payload, no references handed out |
| `RefCell<T>` | One counter check per borrow, panics on violation | Single-threaded graphs; the runtime check is the price of the dynamic borrow |
| `UnsafeCell<T>` | No runtime check, unsafe | Building a new primitive; the foundation under all of the above |
| `Mutex<T>` / `RwLock<T>` | Atomic operations when uncontended; a contended lock puts the thread to sleep | Cross-thread mutation |
| `Atomic*` | One atomic operation; what it compiles to depends on the ordering and the target (Domain 4) | Scalar shared state |
| `ArcSwap<T>` (crate `arc-swap`) | Built for read-mostly data; a write publishes a new `Arc` | Read-mostly config or routing tables |

The table orders the mechanisms; it does not time them. The figures that have a source
are for the two atomic rows: an uncontended atomic read-modify-write is `lock add` or
`lock xadd` on x86-64, listed at 18 clock cycles on Intel Skylake and about 8 on AMD
Zen 3 and Zen 4 (Agner Fog, "Instruction tables", edition of 2025-09-20), and an
uncontended mutex lock and unlock was 25 ns on 2009 server hardware (Jeff Dean, LADIS
2009 keynote). No primary source times a `Cell` or `RefCell` access: both compile to
ordinary loads, stores and, for `RefCell`, a compare on the borrow counter. To measure
on the target, use the criterion benchmark in `performance-tuning.md` (it has
`fetch_add` and an uncontended `Mutex`; add the cell under review the same way), and
read the assembly of the access with `cargo asm`.

## API design consequences

- Prefer returning owned values or indices over references from constructors and
  factories; a returned reference ties the caller's structure to yours forever.
- Take `&str`/`&[T]` in arguments, return `String`/`Vec<T>` unless the caller
  supplied the buffer. The exception is the hot path, where the caller supplies the
  buffer and you take `&mut String`/`&mut Vec<T>`.
- `impl Trait` in return position hides the concrete type but also fixes what it
  captures — in edition 2024 it captures all in-scope generic parameters, lifetimes
  included, by default, which is usually what you want and occasionally the source of
  a surprising error; a `+ use<...>` bound (Rust 1.82 or later, any edition) lists
  exactly the parameters to capture.
- When a struct wants a lifetime parameter, ask first whether it should own the data
  instead. A struct with `'a` is a view; a struct that owns is a value. Views are
  correct in parsers and iterators, and a liability in configuration and state.
