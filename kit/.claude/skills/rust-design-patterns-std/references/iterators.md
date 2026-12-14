# Iterators: laziness, size hints and what `collect` does

The everyday iterator vocabulary (`iter`, `iter_mut`, `into_iter`, adapters, `FromIterator`,
writing `next`) is in `.claude/skills/rust-idioms/references/traits.md`. This file is about
what an iterator pipeline costs and what the standard library does with the information an
iterator gives it, in Rust 1.100.

Sources: the `std::iter` module page and the pages of `Iterator`, `ExactSizeIterator`,
`FusedIterator`, `DoubleEndedIterator`, `TrustedLen` and `ControlFlow`; the `FromIterator for
Vec` section of the `Vec` page; the 1.100.1 source of `alloc/src/vec/spec_from_iter_nested.rs`,
`vec/mod.rs` (`extend_desugared`) and `vec/in_place_collect.rs`.

## What a pipeline is

- **An adapter is a struct that holds the previous iterator and a closure.** `map`, `filter`,
  `zip` and the rest build a nested type; nothing runs until a consumer calls `next` (`for`,
  `collect`, `sum`, `fold`, `try_fold`, `for_each`). The `std::iter` page calls this laziness and
  the compiler warns when an adapter chain is dropped unused.
- **The chain is one concrete type**, so the compiler sees every closure and can inline the
  whole loop. Behind `Box<dyn Iterator>` each `next` is an indirect call and the box is an
  allocation. Return `impl Iterator<Item = T>` (with `+ use<...>` from 1.82 when the captured
  lifetimes need stating) unless the concrete type must vary at run time.
- **Iterators over slices carry their own bounds.** A `for` loop over `slice.iter()`, `zip` of
  two slices, `chunks_exact` (1.31) and `as_chunks::<N>` (1.88, fixed-size arrays plus a
  remainder) do not index, so there is no bounds check to remove. Whether the optimiser removes
  the checks of an index loop is covered in
  `.claude/skills/rust-compiler-codegen-build/references/codegen-control.md`.

## The size hint and the traits that refine it

| Trait | Promise | Enforced? |
|---|---|---|
| `Iterator::size_hint` | `(lower, upper)` bounds on the remaining items; default `(0, None)` | No. The documentation says a buggy iterator may break it and unsafe code must not trust it |
| `ExactSizeIterator` | `size_hint` is exact; gives `len()` | No: a safe trait, so unsafe code still may not rely on it. `is_empty` is nightly-only in 1.100 |
| `FusedIterator` | After the first `None`, always `None` | No; lets `fuse()` cost nothing |
| `DoubleEndedIterator` | `next_back`; needed by `rev`, `rposition`, `last`-style access from the end | Yes, by the type system |
| `TrustedLen` | The size hint is exact (or the length exceeds `usize::MAX`) | Unstable and `unsafe` to implement; std's own iterators use it |

Consequences:

- **`Chain` is not `ExactSizeIterator`**, even of two exact iterators: the sum could exceed
  `usize::MAX` (the `ExactSizeIterator` page explains this case).
- **`filter`, `filter_map`, `skip_while`, `take_while` and `flat_map` report a lower bound of
  0** (or close to it), so whatever collects them grows as it goes.
- **Write `size_hint` for your own iterators.** It is what lets `collect` and `extend` reserve
  once. If you also implement `ExactSizeIterator`, the hint must be exact.

## What `collect::<Vec<_>>()` and `extend` do with the hint

The `Vec` page lists the strategies it "may use": preallocate from `size_hint` (and panic if
the iterator yields a number of items outside its own bounds), grow as if pushing one item at a
time, or iterate in place on the source allocation. In the 1.100.1 source:

- a general iterator takes its first item, then allocates `max(minimum, lower + 1)`, and each
  time the vector fills it calls `reserve(lower + 1)` (`extend_desugared`), which grows the
  capacity to at least double (`grow_amortized` in `raw_vec`);
- a `TrustedLen` iterator allocates its upper bound once;
- `vec.into_iter()` (or a `Box<[T]>` or `BinaryHeap` turned into an iterator) followed by
  adapters that never yield more items than they consume, and output elements no larger or
  more aligned than the input, may write the results into the source buffer
  (`in_place_collect.rs`). That is an implementation detail with one documented side effect:
  the result keeps the source's capacity. The `Vec` page recommends `shrink_to_fit`, or
  collecting into `Box<[T]>`, before storing such a vector for long.

The program below counts allocator calls. It ran on the Rust Playground (stable 1.100.1, debug
and release), clean under Clippy, and under Miri with Stacked Borrows and Tree Borrows.

```rust
use std::alloc::{GlobalAlloc, Layout, System};
use std::iter::FusedIterator;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Counts the calls that obtain memory: `alloc`, `alloc_zeroed` and `realloc`.
struct Counting;

static CALLS: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every method forwards its arguments unchanged to `System`, which upholds the
// `GlobalAlloc` contract; the counter never touches the memory handed out.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        CALLS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the caller upholds the contract of `alloc` for `layout`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        CALLS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the caller upholds the contract of `alloc_zeroed` for `layout`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        CALLS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the caller upholds the contract of `realloc`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` was returned by `System` for `layout` (the caller's contract).
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Runs `work` and returns its result with the number of allocator calls it made.
fn counted<R>(work: impl FnOnce() -> R) -> (R, usize) {
    let before = CALLS.load(Ordering::Relaxed);
    let result = work();
    (result, CALLS.load(Ordering::Relaxed) - before)
}

/// The little-endian `u32` words of a byte slice; a tail shorter than four bytes is ignored.
#[derive(Clone)]
struct Words<'a> {
    rest: &'a [u8],
}

impl Iterator for Words<'_> {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        let (word, rest) = self.rest.split_first_chunk::<4>()?;
        self.rest = rest;
        Some(u32::from_le_bytes(*word))
    }

    // Exact bounds let `collect` and `extend` reserve once.
    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.rest.len() / 4;
        (remaining, Some(remaining))
    }
}

// `size_hint` is exact, so the length is known; once `next` returns `None` it keeps
// doing so. Both traits are safe: unsafe code may not rely on either promise.
impl ExactSizeIterator for Words<'_> {}
impl FusedIterator for Words<'_> {}

/// A boxed iterator costs an allocation per call and an indirect call per item.
fn boxed_above(words: Words<'_>, limit: u32) -> Box<dyn Iterator<Item = u32> + '_> {
    Box::new(words.filter(move |&word| word > limit))
}

/// The same pipeline with its type left to the compiler: no allocation, calls inlinable.
fn above(words: Words<'_>, limit: u32) -> impl Iterator<Item = u32> + '_ {
    words.filter(move |&word| word > limit)
}

/// Fewer under Miri, which interprets every step.
const WORDS: usize = if cfg!(miri) { 100 } else { 1_000 };

fn main() {
    let bytes: Vec<u8> = (0..=255).cycle().take(4 * WORDS + 3).collect();
    let words = Words { rest: &bytes };
    assert_eq!(words.len(), WORDS);

    // Exact size: one allocation of the right size.
    let (all, exact_calls) = counted(|| words.clone().collect::<Vec<u32>>());
    assert_eq!((all.len(), exact_calls), (WORDS, 1));

    // `filter` cannot know its length (lower bound 0), so the Vec grows as it goes.
    let (high, filtered_calls) =
        counted(|| above(words.clone(), u32::MAX / 2).collect::<Vec<u32>>());
    println!(
        "collect after filter: {} items, {filtered_calls} allocator calls",
        high.len()
    );

    // A buffer kept across calls costs nothing once it is large enough.
    let mut out: Vec<u32> = Vec::with_capacity(WORDS);
    let ((), reuse_calls) = counted(|| {
        for _ in 0..3 {
            out.clear();
            out.extend(above(words.clone(), u32::MAX / 2));
        }
    });
    assert_eq!(reuse_calls, 0);

    let ((), boxed_calls) = counted(|| {
        let sum: u64 = boxed_above(words.clone(), u32::MAX / 2)
            .map(u64::from)
            .sum();
        assert!(sum > 0);
    });
    assert_eq!(boxed_calls, 1);

    // `Vec` -> `into_iter` -> adapters -> `collect::<Vec<_>>` may reuse the source
    // allocation. That is an implementation detail; this only reports what happened.
    let source: Vec<u32> = (0..).take(WORDS).collect();
    let address = source.as_ptr();
    let doubled: Vec<u32> = source.into_iter().map(|n| n * 2).collect();
    println!("collected in place: {}", doubled.as_ptr() == address);

    // A reused allocation keeps its capacity even when few items survive.
    let few: Vec<u32> = doubled.into_iter().filter(|&n| n < 8).collect();
    println!("{} items in a capacity of {}", few.len(), few.capacity());
    let tight: Box<[u32]> = few.into_boxed_slice();
    assert_eq!(tight.len(), 4);

    // Stop at the first failure without a second pass: `try_fold` short-circuits.
    let total = all
        .iter()
        .try_fold(0_u32, |sum, &word| sum.checked_add(word));
    assert_eq!(total, None);
    let small = [1_u32, 2, 3]
        .iter()
        .try_fold(0_u32, |sum, &n| sum.checked_add(n));
    assert_eq!(small, Some(6));

    // `by_ref` lends the iterator: read a header, then hand the rest on.
    let mut stream = Words { rest: &bytes };
    let header: Vec<u32> = stream.by_ref().take(2).collect();
    assert_eq!((header.len(), stream.len()), (2, WORDS - 2));
}
```

Output on stable 1.100.1, debug and release alike:

```text
collect after filter: 488 items, 8 allocator calls
collected in place: true
4 items in a capacity of 1000
```

The eight calls for 488 items are one allocation and seven reallocations, each copying what
was collected so far. `Vec::with_capacity` plus `extend` on a buffer kept across calls made
none. The in-place collect reused the source buffer, and so the four surviving items kept a
capacity of 1,000 until `into_boxed_slice` dropped the excess.

## Internal iteration and early exit

- **`for_each`, `fold`, `try_fold` and `try_for_each` let the iterator drive the loop.** The
  `Iterator::for_each` documentation says this "may also be faster" than a `for` loop for
  adapters like `Chain`, which can then run each half as its own loop. It is a possibility, not
  a promise: measure before rewriting a loop for it.
- **`try_fold` and `try_for_each` stop at the first `Err`, `None` or `ControlFlow::Break`**
  (`ControlFlow`, 1.55), so a validation, a checked sum or a search needs one pass and no flag.
- **`sum` of a primitive integer panics on overflow when overflow checks are on** (the
  `Iterator::sum` documentation; the dev and test profiles turn them on by default). With them
  off, as in the release profile, rustc's result wraps without a sign. Use `try_fold` with
  `checked_add` when the inputs come from outside.

## Pitfalls that cost time

| Pattern | Cost | Instead |
|---|---|---|
| `collect()` into a new `Vec` per message | One allocation, plus regrowth when the hint is 0 | `clear` + `extend` on a kept buffer, or pass the iterator on |
| `.cloned()` or `.map(Clone::clone)` before a `filter` or `take` | Clones items that are then discarded | Clone after filtering; Clippy's `iter_overeager_cloned` (group `perf`, on by default) catches common cases |
| `collect` then `len()` or `is_empty()` | An allocation to count | `count()`, `any()`, or `ExactSizeIterator::len()`; Clippy's `needless_collect` is in `nursery` (off by default) |
| `nth(k)` on a general iterator | O(k) in the provided implementation, which steps past each item | Index a slice, or keep the position |
| `Box<dyn Iterator>` returned per call | An allocation and an indirect call per item | `impl Iterator` |
| A long-lived `Vec` built by in-place collect from a big source | The big capacity lives on | `shrink_to_fit` or `Box<[T]>` |
| `chars().nth(i)` or `chars().count()` on a string | O(n) UTF-8 decoding | Work in byte offsets (`references/strings-paths-cow.md`) |

## On a hot path

1. Pipelines are free of allocation unless they end in `collect`, `to_vec`, `Box::new` or a
   `String`; keep the consumer on the caller's buffer.
2. Give custom iterators an honest `size_hint`; it is the only information `collect` and
   `extend` get.
3. Prove "no allocation" with a counting allocator in a test, as above; prove "no bounds check"
   by reading the assembly (`cargo asm`, or Compiler Explorer), not by assuming it.
4. A rewrite between an index loop and an iterator chain is a measurement question
   (`.claude/rules/rust/performance.md`); the standard library promises neither form is faster.
