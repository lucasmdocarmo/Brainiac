# Rust for C++ engineers: a verified mapping and the common mistranslations

For an engineer fluent in modern C++ who writes or reviews Rust. Each row states the Rust rule
with its source; the C++ side cites cppreference. Where the two languages look alike but
differ, the difference is the point. Rust 1.100, edition 2024; C++ up to C++23.

Sources: the Rust Reference (destructors, behaviour considered undefined, behaviour not
considered unsafe, unsafety, constant evaluation, operator expressions, trait objects, type
layout), the pages of `std::marker::Copy`, `std::mem`, `Box`, `Rc`, `Arc`, `HashMap` and
`BTreeMap`; cppreference (destructors, `std::move`, `std::shared_ptr`, `std::unordered_map`,
`constexpr`, undefined behaviour); and compile probes on the Playground for the error codes
quoted.

## Ownership, lifetime, moves

| C++ | Rust | The difference that matters |
|---|---|---|
| RAII with destructors | RAII with `Drop` | The same idea. Rust has no copy or move constructors and no user code runs when a value moves |
| Members destroyed in reverse order of declaration (cppreference, "Destructors") | Struct fields dropped **in declaration order** (Reference, "Destructors") | Locals are destroyed in reverse order in both. A field that must be destroyed before a sibling (it uses a resource the sibling owns) is declared **before** it in Rust and **after** it in C++ |
| `std::move` casts to an rvalue; the source stays usable, standard library types are "valid but unspecified" afterwards | A move transfers the value; the compiler rejects any later use of the source (E0382) | No moved-from state to reason about. `mem::take` and `mem::replace` leave an explicit value when one is needed |
| Move is whatever the move constructor does | A move or a copy is a bitwise copy of the value, "sometimes optimized away" (the `Copy` documentation) | A value cannot know its own address across a move: self-referential types need `Pin` |
| Trivially copyable / copy constructor | `Copy` (implicit bitwise copy) and `Clone` (explicit `.clone()`) | Copies of non-`Copy` types are always visible in the source |
| `unique_ptr<T>` | `Box<T>` | A `Box` is never null; `Option<Box<T>>` is the nullable form and is guaranteed the same size |
| `shared_ptr<T>`: control-block counts are thread-safe (cppreference) | `Arc<T>` (atomic counts); `Rc<T>` (non-atomic, single thread only, enforced by `!Send`) | C++ has no standard non-atomic shared pointer; Rust makes the cheaper one safe to offer |
| `weak_ptr` | `Weak` | `upgrade` returns `Option` |
| `make_shared` (one allocation) | `Rc::new`, `Arc::new` (one allocation: counts and value together) | `enable_shared_from_this` has `Rc::new_cyclic` / `Arc::new_cyclic` as the closest counterpart |
| References can dangle; iterator invalidation is undefined behaviour | The borrow checker rejects a mutation while a borrow is live (E0502) | `for x in &v { v.push(..) }` does not compile; restructure, or collect changes and apply after |

The drop-order row compiles into the example at the end of this file: the log reads
`temporary, first, second, local b, local a`.

## Types, generics and dispatch

- **Generics are checked at the definition.** A generic body may use only what its bounds
  provide, and errors point at the definition; the parts of an unconstrained C++ template that
  depend on its parameters are checked only when it is instantiated. Rust traits resemble C++20
  concepts but are nominal: a type satisfies a trait only through an explicit `impl`.
- **Monomorphisation is the same trade as templates**: fast calls, more code. There is no stable
  specialisation, no variadic generics and no SFINAE; const generics accept integers, `bool`
  and `char` (`.claude/skills/advanced-rust-engineering/references/traits-and-type-system.md`).
- **Dynamic dispatch puts the vtable pointer in the reference, not in the object.** A
  `&dyn Trait` or `Box<dyn Trait>` is a data pointer plus a vtable pointer (Reference, "Trait
  objects"); a struct carries no vptr, so a type pays for dynamic dispatch only where it is used
  through `dyn`.
- **No inheritance of data.** Default methods give code reuse; supertraits mean "also
  implements", not "is a"; composition and `enum`s cover the rest (`references/patterns-behaviour.md`).
- **No overloading and no default arguments.** Use distinct names, a trait, `Option`
  parameters sparingly, or a builder (`references/patterns-types.md`).
- **No implicit numeric conversions.** `u64::from(x)` for widening, `try_from` for narrowing;
  `as` truncates or wraps without a sign (`.claude/rules/rust/security.md`).

## Errors

| C++ | Rust |
|---|---|
| Exceptions for recoverable errors | `Result<T, E>` and `?`; `?` converts the error with `From` |
| `noexcept` | No annotation: any function may panic. A panic is for bugs (foundation 2) |
| An exception leaving a destructor ends in `std::terminate` (destructors are implicitly `noexcept`; a `noexcept(false)` one terminates if it throws during unwinding) | A panic in `Drop` during unwinding "will likely abort" (the `Drop` documentation) |
| `catch (...)` at a boundary | `std::panic::catch_unwind` at a thread or FFI boundary only; a panic that reaches an `extern "C"` function aborts since Rust 1.81 |
| Error codes and `errno` | Typed error enums that the compiler makes callers handle (`Result` is `#[must_use]`) |

## Compile-time evaluation

- **`const fn` is like a `constexpr` function**: callable at run time, evaluated at compile time
  in a const context. "Expressions in const contexts are always evaluated at compile time"
  (Reference, "Constant evaluation"); elsewhere the compiler may or may not.
- **An inline `const { ... }` block (1.79) is a const context**, so `const { assert!(...) }`
  inside a generic function is a per-instantiation compile-time check, the closest thing to a
  `static_assert` on a template parameter. C++20's `consteval` (an immediate function) has no
  direct counterpart; a `const` item or block forces evaluation at the use instead.
- **`const` items are values inlined at each use**; a `static` is one object with one address.
  Mutable global state is `static` with interior mutability (`Mutex`, atomics, `OnceLock`);
  `static mut` references are denied by default in edition 2024 (`static_mut_refs`).
- **What `const fn` may do is limited on stable** (for example, it cannot allocate on the
  heap); the Reference's constant-evaluation chapter lists what is allowed.

## Undefined behaviour

| Situation | C++ | Rust (safe code) |
|---|---|---|
| Signed integer overflow | Undefined (cppreference) | Defined: panics when overflow checks are on (debug builds by default), otherwise wraps in two's complement; "the programmer has made an error" either way (Reference, "Behavior not considered unsafe") |
| Out-of-bounds index | Undefined for `vector::operator[]` unless the implementation is hardened (a C++26 draft feature) | Panics; `get` returns `Option` |
| Data race | Undefined | Rejected at compile time by `Send` and `Sync` |
| Use after free, dangling reference | Undefined | Rejected by the borrow checker |
| Reading uninitialised memory | Undefined (C++26 draft: erroneous behaviour for automatic variables) | Rejected; `MaybeUninit` in `unsafe` code |
| Aliasing | Type-based ("strict aliasing") | Not reachable from safe code. For `unsafe` code the Reference's principles are about references, not types: `&T` sees no writes (outside `UnsafeCell`), `&mut T` is unique while live; it lists no type-based rule, and says the exact rules are not settled |

`unsafe` does not switch any of this off. It permits a short list of extra operations
(dereferencing a raw pointer, calling an `unsafe` function, accessing a mutable or external
`static`, reading a union field, implementing an `unsafe` trait, among others; the Reference's
"Unsafety" chapter has the full list), and the borrow checker still checks every reference.
What `unsafe` code must uphold is in `.claude/skills/rust-unsafe-ffi-security/SKILL.md`.

## Containers

| C++ | Rust | What changes |
|---|---|---|
| `std::vector` | `Vec` | No small-buffer optimisation; growth unspecified in both |
| `std::string` | `String` | Always on the heap (no SSO); always UTF-8 |
| `std::string_view`, `std::span` | `&str`, `&[T]` | Checked by the borrow checker; `&str` is valid UTF-8 |
| `std::deque` | `VecDeque` | A ring buffer that moves elements when it grows; the borrow checker keeps references from dangling |
| `std::unordered_map` | `HashMap` | Node-based in C++, with references stable until the element is erased (cppreference); open addressing in Rust, where an insert may move every entry and holding a reference across it does not compile |
| `std::map`, `std::set` | `BTreeMap`, `BTreeSet` | A B-tree with several keys per node, not a red-black tree; no node handles |
| `std::list` | `LinkedList` | Rarely the right choice in either language (`references/collections.md`) |
| `std::priority_queue` | `BinaryHeap` | Both max-heaps by default; `Reverse` for a min-heap |
| `std::optional`, `std::variant` | `Option`, `enum` | Exhaustive `match`; niches make many `Option`s free |
| `std::function` | `impl Fn`, `Box<dyn Fn>` | Generic closures allocate nothing |

## Mistranslations to catch in review

- **A class hierarchy rebuilt with traits and `Box<dyn Base>` everywhere**, where an `enum` of
  the known cases would be checked, allocation-free and faster to match.
- **`Rc<RefCell<T>>` or `Arc<Mutex<T>>` as the translation of a raw or shared pointer graph.**
  Prefer one owner and indices (`references/api-and-anti-patterns.md`).
- **Getters and setters for every field and out-parameters for every result.** Return values
  (tuples are cheap) and keep fields private only where an invariant needs it; caller-supplied
  buffers are for hot paths.
- **Exceptions translated to panics**, or every error to `Box<dyn Error>` in a library.
- **Index loops copied from C++** (`for i in 0..v.len()`), which keep a bounds check per access
  unless the optimiser removes it; iterate instead.
- **Pointer-stable containers assumed**: code that stores a reference into a `Vec` or
  `HashMap` and then inserts does not compile; store an index or a key.
- **Overflow assumed to wrap** (or to be undefined and "never happen"): state it with
  `wrapping_*`, `checked_*` or `saturating_*`.
- **`static mut` singletons**: taking a reference to a `static mut` is denied by default in
  edition 2024 (`static_mut_refs`), and every access needs `unsafe`; pass the value, or use
  `OnceLock`.

## The example

Built and run on the Rust Playground (stable 1.100.1, debug and release), clean under Clippy and
rustfmt. The two snippets in the table that do not compile (iterator invalidation, use after a
move) were compiled separately and fail with E0502 and E0382.

```rust
#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::mem;

/// Records its name in a shared log when dropped.
struct Noisy<'log> {
    name: &'static str,
    log: &'log RefCell<Vec<&'static str>>,
}

impl Drop for Noisy<'_> {
    fn drop(&mut self) {
        self.log.borrow_mut().push(self.name);
    }
}

/// Fields are dropped in declaration order: `first`, then `second` (C++ destroys
/// members in reverse order of declaration).
#[expect(dead_code, reason = "the fields are only ever dropped")]
struct Pair<'log> {
    first: Noisy<'log>,
    second: Noisy<'log>,
}

/// Evaluated by the compiler when used in a constant, and callable at run time.
const fn triangle(n: u64) -> u64 {
    n * (n + 1) / 2
}

const TRIANGLES: [u64; 5] = {
    let mut table = [0; 5];
    let mut i = 0;
    while i < table.len() {
        table[i] = triangle(i as u64);
        i += 1;
    }
    table
};

/// A compile-time check per instantiation, like a `static_assert` in a template
/// (inline `const` blocks, Rust 1.79).
fn store_inline<T: Copy>(slot: &mut [T; 4], index: usize, value: T) -> bool {
    const { assert!(size_of::<T>() <= 16, "too large to store inline") };
    match slot.get_mut(index) {
        Some(place) => {
            *place = value;
            true
        }
        None => false,
    }
}

/// A bound is checked where the generic is defined, not where it is instantiated.
fn largest<T: PartialOrd + Copy>(items: &[T]) -> Option<T> {
    let (&first, rest) = items.split_first()?;
    Some(
        rest.iter()
            .fold(first, |best, &x| if x > best { x } else { best }),
    )
}

fn main() {
    let log = RefCell::new(Vec::new());
    {
        let _a = Noisy {
            name: "local a",
            log: &log,
        };
        let _b = Noisy {
            name: "local b",
            log: &log,
        };
        let _pair = Pair {
            first: Noisy {
                name: "first",
                log: &log,
            },
            second: Noisy {
                name: "second",
                log: &log,
            },
        };
        // `let _ = value` does not bind: a temporary is dropped at once.
        let _ = Noisy {
            name: "temporary",
            log: &log,
        };
    }
    assert_eq!(
        *log.borrow(),
        ["temporary", "first", "second", "local b", "local a"]
    );

    // A move leaves no moved-from object to use; `mem::take` leaves an explicit one.
    let mut orders = vec![1, 2, 3];
    let taken = mem::take(&mut orders);
    assert!(orders.is_empty() && taken.len() == 3);
    let moved = taken; // `taken` can no longer be named: the compiler rejects any use
    assert_eq!(moved, [1, 2, 3]);

    assert_eq!(TRIANGLES, [0, 1, 3, 6, 10]);
    let at_run_time = triangle(moved.len() as u64);
    assert_eq!(at_run_time, 6);

    let mut slots = [0_u64; 4];
    let stored = store_inline(&mut slots, 2, 7);
    assert!(stored && slots[2] == 7);

    // Integer overflow is not undefined: checked, wrapping and saturating forms say which
    // result is wanted; plain `+` panics when overflow checks are on (debug by default).
    assert_eq!(i32::MAX.checked_add(1), None);
    assert_eq!(i32::MAX.wrapping_add(1), i32::MIN);
    assert_eq!(250_u8.saturating_add(10), 255);
    // No implicit narrowing: `try_from` reports what `as` would silently truncate.
    assert!(u8::try_from(300_u32).is_err());
    assert_eq!(300_u32 as u8, 44);

    assert_eq!(largest(&[3.5, -1.0, 9.25]), Some(9.25));
    assert_eq!(largest::<u8>(&[]), None);
}
```

## On a hot path, for C++ habits

- There is no small-string optimisation: a `String` per message is an allocation per message.
- `Arc::clone` is an atomic increment like a `shared_ptr` copy; pass `&T` instead.
- Bounds checks are the default; remove them with iterators and slice patterns, and check the
  assembly before reaching for `get_unchecked`
  (`.claude/skills/rust-compiler-codegen-build/references/codegen-control.md`).
- `#[inline]`, `#[cold]` and `std::hint::cold_path` (stable since 1.95) are the counterparts of
  `inline`, `[[unlikely]]`-style hints; `likely`/`unlikely` are not stable in 1.100. Measure
  before adding any (`.claude/rules/rust/hot-path.md`).
