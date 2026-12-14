# `GlobalAlloc`, `Allocator` and `Layout`: the contracts

Read this before implementing either allocator trait, before reviewing an implementation, and
when deciding whether a collection can take an allocator on the toolchain the repo builds with.

Checked on 2026-11-26 against the documentation of `std::alloc` for Rust 1.100.0 and the release
notes, and again on 2026-12-07. The examples were built and run on the Rust Playground (stable
1.100.0, edition 2024, and again on 1.100.1), are clean under Clippy 0.1.100 and unchanged by
rustfmt, and those with `unsafe` were run under Miri with Stacked Borrows and with Tree Borrows.

## Two traits, two jobs

| | `GlobalAlloc` | `Allocator` |
|---|---|---|
| Stable since | Rust 1.28 | Rust 1.100 |
| Used by | Every `Box`, `Vec`, `String`, `Arc` and so on that names no allocator | One value: `Vec<T, A>`, `Box<T, A>` |
| Installed with | `#[global_allocator]` on a `static`, once in the crate graph | Passing a value: `Vec::new_in(a)` |
| Allocation result | `*mut u8`, null on failure | `Result<NonNull<[u8]>, AllocError>`: the block and its real size |
| Zero-sized requests | Undefined behaviour to ask for one | Allowed; the implementation must handle them |
| Receiver | `&self` on a `static`, so it must be `Sync` | `&self`; may be a reference, a zero-sized type or a smart pointer |
| Can hold state per instance | Only in statics | Yes: this is what makes arenas and pools usable with `Vec` |

Choose `GlobalAlloc` to change the allocator of the whole program (jemalloc, mimalloc, a counting
wrapper). Choose `Allocator` to give one data structure its own memory (an arena for a request, a
pool for one message type) and leave the rest of the program alone.

## What is stable in Rust 1.100, and what is not

The release notes for 1.100.0 (2026-11-12), "Stabilize custom allocators", list exactly these:

- The trait `std::alloc::Allocator` with all its methods, and the types `Global` and `System` as
  allocators.
- `impl Allocator` for `Global`, `System`, `&A`, `&mut A`, `Box<T, A>`, `Rc<T, A>` and `Arc<T, A>`
  where the inner type is an allocator.
- `Box`: `new_in`, `from_raw_in`, `from_non_null_in`, `into_raw_with_allocator`,
  `into_non_null_with_allocator`, `allocator`.
- `Vec`: `new_in`, `with_capacity_in`, `from_raw_parts_in`, `from_parts_in`,
  `into_raw_parts_with_allocator`, `into_parts_with_allocator`, `allocator`.

Everything a `Vec<T, A>` or `Box<T, A>` can do once it exists is stable too, because those methods
were always generic over `A`: `push`, `extend`, `reserve`, `try_reserve`, `shrink_to`, `drain`,
sorting, `into_boxed_slice`, `Box<dyn Trait, A>`. `Clone` needs `A: Clone`.

Still unstable in 1.100. Each row was compiled on stable 1.100.0 and rejected with E0658; the
feature is `allocator_ext` (tracking issue 163177) unless the row names another:

| Not usable on stable | Note |
|---|---|
| `Box::try_new_in`, `Box::pin_in`, `Box::new_uninit_slice_in` and the other `Box::*_in` constructors not listed above | Use `Box::new_in`, or `Vec::with_capacity_in` then `into_boxed_slice` |
| `Vec::try_with_capacity_in`, `[T]::to_vec_in` | Use `Vec::new_in` then `try_reserve_exact` (stable since 1.57) |
| `VecDeque<T, A>`, `HashMap<K, V, S, A>`, `BTreeMap<K, V, A>` (also feature `btreemap_alloc`): even naming the type with an allocator parameter is rejected | For a hash map with an allocator on stable, `hashbrown` 0.17 takes an `allocator-api2` 0.2 allocator (a default feature) |
| `Rc::new_in`, `Arc::new_in` | |
| `String` | It has no allocator parameter at all |
| The trait `AllocatorClone` | Marked experimental in `std::alloc`, with `StaticAllocator` and `GlobalAllocator` |
| `std::alloc::set_alloc_error_hook` | Feature `alloc_error_hook`, issue 51245 |

Before 1.100 the whole API was nightly-only (`#![feature(allocator_api)]`). Check `rust-version`
in `Cargo.toml` before using it; for older toolchains see "Older toolchains" below.

## `Layout`

A `Layout` is a size and an alignment. Its invariants (`std::alloc::Layout`):

- The alignment is a power of two, never zero.
- The size, rounded up to a multiple of the alignment, does not exceed `isize::MAX`.
- The size may be zero. `GlobalAlloc` forbids zero-sized requests; `Layout` does not.

`Layout::from_size_align` checks the first two and returns `LayoutError` otherwise.
`from_size_align_unchecked` is `unsafe` and skips the checks.

```rust
use std::alloc::{Layout, LayoutError};

#[repr(C)]
struct Header {
    sequence: u64,
    kind: u8,
}

/// Rounds `address` up to a multiple of `align`. `align` must be a power of two, which a
/// `Layout` guarantees for its own alignment. Returns `None` on overflow.
fn align_up(address: usize, align: usize) -> Option<usize> {
    debug_assert!(align.is_power_of_two());
    Some(address.checked_add(align - 1)? & !(align - 1))
}

fn main() -> Result<(), LayoutError> {
    // A type's layout: its size is always a multiple of its alignment.
    let header = Layout::new::<Header>();
    assert_eq!((header.size(), header.align()), (16, 8));

    // An array of `n` values. The error case is overflow of `isize`, not exhaustion.
    let prices = Layout::array::<u32>(1000)?;
    assert_eq!((prices.size(), prices.align()), (4000, 4));
    assert!(Layout::array::<u64>(usize::MAX).is_err());

    // A header followed by a payload, as one block: `extend` returns the combined layout
    // and the offset of the second part. `pad_to_align` adds the trailing padding that a
    // `repr(C)` struct would have.
    let (block, payload_offset) = header.extend(Layout::array::<u16>(3)?)?;
    assert_eq!(payload_offset, 16);
    assert_eq!(block.size(), 22);
    assert_eq!(block.pad_to_align().size(), 24);

    // A cache-line aligned buffer. `align_to` raises the alignment and leaves the size.
    let line = Layout::from_size_align(100, 64)?;
    assert_eq!(line.pad_to_align().size(), 128);
    assert_eq!(Layout::new::<u8>().align_to(64)?.size(), 1);

    // What `from_size_align` rejects: an alignment that is zero or not a power of two, and
    // a size that overflows `isize` when rounded up to the alignment. A size of zero is
    // accepted.
    assert!(Layout::from_size_align(8, 0).is_err());
    assert!(Layout::from_size_align(8, 24).is_err());
    assert!(Layout::from_size_align(isize::MAX as usize, 16).is_err());
    assert_eq!(Layout::from_size_align(0, 8)?.size(), 0);

    // Zero-sized types have a layout too: size 0, and the alignment still counts.
    assert_eq!(Layout::new::<()>().size(), 0);
    assert_eq!(Layout::new::<[u64; 0]>().align(), 8);

    // The arithmetic every bump allocator uses.
    assert_eq!(align_up(13, 8), Some(16));
    assert_eq!(align_up(16, 8), Some(16));
    assert_eq!(align_up(usize::MAX, 8), None);
    Ok(())
}
```

Version notes: `Layout::array`, `extend`, `pad_to_align` and `align_to` are stable since 1.44;
`Layout::repeat` and `Layout::dangling_ptr` since 1.95.

What to remember:

- **Use `Layout::array::<T>(n)`, not `n * size_of::<T>()`.** The multiplication can overflow;
  `Layout::array` returns an error instead.
- **`align_to` does not pad the size.** A 1-byte layout aligned to 64 is still 1 byte. Call
  `pad_to_align` when the block must end on an alignment boundary.
- **`extend` adds no trailing padding.** To match a `repr(C)` struct, call `pad_to_align` after the
  last field. There is no way to compute the layout of a default (`repr(Rust)`) struct by hand:
  it is unspecified.
- **The layout given at deallocation must match the allocation.** For `GlobalAlloc` it must be the
  same layout. For `Allocator` the alignment must be the same and the size must lie between the
  requested size and the size the allocator returned ("memory fitting").

## Zero-sized types

A zero-sized type (`()`, `struct Marker;`, `[u64; 0]`, a closure that captures nothing) needs no
memory, but a pointer to one must still be non-null and aligned.

- `Vec<T>` of a zero-sized `T` "will not allocate" and reports a capacity of `usize::MAX`. A
  `Box` of a zero-sized value may use any aligned non-null pointer.
- `Box`'s destructor does not call `deallocate` for a zero-sized value (`std::boxed`, "Memory
  layout"). So an allocator must not hand out real memory for a zero-sized request and expect to
  get it back.
- In `GlobalAlloc::alloc`, a zero-sized layout is undefined behaviour: the caller must not do it.
  Generic code that calls `std::alloc::alloc` itself must test `layout.size() == 0` first and
  use a dangling pointer (`NonNull::dangling()`, or `Layout::dangling_ptr()` since 1.95).
- In `Allocator::allocate`, a zero-sized layout is legal and the implementation must return a
  non-null pointer aligned for the layout. The documentation names the trap: an underlying
  allocator that does not support size 0 (it names jemalloc) or answers it with a null pointer
  (it names `libc::malloc`) "must be caught by the implementation".

The arena in `writing-allocators.md` shows the usual answer: a zero-sized request moves the bump
pointer only as far as alignment needs and returns that position.

## `GlobalAlloc`: what the implementor promises

```text
pub unsafe trait GlobalAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8;
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout);
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 { ... }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 { ... }
}
```

The trait is `unsafe` to implement. The documented requirements:

1. **Do not touch live blocks.** Reading, writing or freeing memory that is currently allocated
   is undefined behaviour; it belongs to the user until `dealloc`.
2. **Do not unwind.** A panic that leaves any of these methods is undefined behaviour. No
   `unwrap`, no `expect`, no indexing that can fail, no arithmetic that can overflow in a debug
   build.
3. **Honour the layout.** The block has at least `layout.size()` bytes and its address is a
   multiple of `layout.align()`. Return null on failure.
4. **`realloc` keeps the prefix** `0..min(old_size, new_size)`, returns a block for the layout
   `(new_size, layout.align())`, and on failure returns null and leaves the old block valid.
   Override the provided method when the underlying allocator can resize in place.
5. **`alloc_zeroed` returns zeroed memory.** Override the provided method when the underlying
   allocator has its own zeroing call.

And what the caller promises, which the implementor may rely on:

- `layout.size()` is not zero.
- `dealloc` and `realloc` receive a pointer this allocator returned and the same layout that
  block was allocated with. For `realloc`, `new_size` is non-zero and does not overflow `isize`
  when rounded up to the alignment.

Three more points decide whether an implementation works in practice:

- **Re-entrance.** Anything the allocator calls must not allocate, or it recurses. The
  documentation's own warning: "on some platforms, `std::sync::Mutex` may allocate". Stay with
  `core`: atomics, `UnsafeCell`, raw pointers. `std` guarantees only that `thread_local!`,
  `std::thread::current`, `park` and `unpark` do not use the global allocator (release notes,
  Rust 1.93). `println!` and `format!` inside an allocator are a recursion bug.
- **It must be `Sync`**, because it lives in a `static` and every thread calls it. A `Cell`
  counter needs `thread_local!`; shared counters need atomics.
- **The compiler may skip it.** Calls through `std::alloc::alloc` are "not equivalent to directly
  invoking the underlying methods": the optimiser may remove or merge allocations, memory is
  treated as uninitialised when handed out and when handed back, and a pointer from
  `std::alloc::alloc` may only be freed through `std::alloc::dealloc` or `realloc`. Never pass a
  pointer from `Box` or `Vec` to the allocator's own methods or to `libc::free`. The
  documentation of `System` says the same about the platform allocator: "it is not valid to mix
  use of the backing system allocator with `System`" (enforced since Rust 1.65).

A wrapper that keeps the live and peak byte counts, with `realloc` accounted correctly:

```rust
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A global allocator that forwards to `System` and keeps the live and peak byte counts.
struct Tracking {
    live: AtomicUsize,
    peak: AtomicUsize,
}

impl Tracking {
    const fn new() -> Self {
        Self {
            live: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
        }
    }

    fn add(&self, bytes: usize) {
        let live = self.live.fetch_add(bytes, Ordering::Relaxed) + bytes;
        self.peak.fetch_max(live, Ordering::Relaxed);
    }

    fn sub(&self, bytes: usize) {
        self.live.fetch_sub(bytes, Ordering::Relaxed);
    }

    /// Bytes requested and not yet freed. Requested sizes, not what the allocator reserved.
    fn live_bytes(&self) -> usize {
        self.live.load(Ordering::Relaxed)
    }

    fn peak_bytes(&self) -> usize {
        self.peak.load(Ordering::Relaxed)
    }
}

// SAFETY: every request is forwarded unchanged to `System`, so the blocks returned and
// released obey the `GlobalAlloc` contract. The bookkeeping uses atomics only: it does not
// allocate, lock or panic, and it never touches the blocks.
unsafe impl GlobalAlloc for Tracking {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller guarantees that `layout` has a non-zero size.
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            self.add(layout.size());
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller guarantees that `layout` has a non-zero size.
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            self.add(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller guarantees that `ptr` is a live block of this allocator that
        // was allocated with `layout`; every block of this allocator comes from `System`.
        unsafe { System.dealloc(ptr, layout) };
        self.sub(layout.size());
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller guarantees that `ptr` is live and was allocated with `layout`,
        // and that `new_size` is non-zero and does not overflow `isize` when rounded up.
        let new_ptr = unsafe { System.realloc(ptr, layout, new_size) };
        // On failure the old block is still live and still counted.
        if !new_ptr.is_null() {
            if new_size >= layout.size() {
                self.add(new_size - layout.size());
            } else {
                self.sub(layout.size() - new_size);
            }
        }
        new_ptr
    }
}

#[global_allocator]
static GLOBAL: Tracking = Tracking::new();

fn main() {
    let before = GLOBAL.live_bytes();

    let mut samples: Vec<u64> = Vec::with_capacity(1024);
    assert_eq!(GLOBAL.live_bytes() - before, 1024 * 8);

    samples.extend(0..2000); // grows: one `realloc`
    let grown = samples.capacity() * 8;
    assert_eq!(GLOBAL.live_bytes() - before, grown);

    samples.truncate(10);
    samples.shrink_to_fit(); // shrinks: another `realloc`
    assert_eq!(GLOBAL.live_bytes() - before, samples.capacity() * 8);

    drop(samples);
    assert_eq!(GLOBAL.live_bytes(), before);
    assert!(GLOBAL.peak_bytes() >= before + grown);
    println!(
        "peak {} bytes, live again {} bytes",
        GLOBAL.peak_bytes(),
        GLOBAL.live_bytes()
    );
}
```

Notes on the example:

- A wrapper that overrides only `alloc` and `dealloc` is still correct, because the provided
  `realloc` and `alloc_zeroed` are built on them. It then never reaches the underlying
  allocator's own resizing and zeroing calls. Forward all four in any wrapper meant for more than a
  test.
- The counts are of requested bytes. What the allocator reserves is more: size classes round up
  and each allocator adds its own bookkeeping. Compare with the process's resident set size
  (`review-checklist.md`).
- `Relaxed` is enough: each counter is independent and nothing else is synchronised through it.
  The two atomic updates per call are shared by every thread; this is a diagnostic allocator,
  not one to leave on a hot path without measuring.
- Outside Miri the program prints a non-zero "live again" figure, because the standard library
  itself holds a few allocations by then.

`#[global_allocator]` rules (the Reference, "The `global_allocator` attribute"): it goes on a
`static` whose type implements `GlobalAlloc`, and it may be used once in the crate graph. Put it
in the binary crate. A library that sets one decides for every program that links it, and two
such libraries cannot be linked together.

## `Allocator`: what the implementor promises

```text
pub unsafe trait Allocator {
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError>;
    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout);
    fn allocate_zeroed(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> { ... }
    unsafe fn grow(&self, ptr: NonNull<u8>, old_layout: Layout, new_layout: Layout)
        -> Result<NonNull<[u8]>, AllocError> { ... }
    unsafe fn grow_zeroed(&self, ptr: NonNull<u8>, old_layout: Layout, new_layout: Layout)
        -> Result<NonNull<[u8]>, AllocError> { ... }
    unsafe fn shrink(&self, ptr: NonNull<u8>, old_layout: Layout, new_layout: Layout)
        -> Result<NonNull<[u8]>, AllocError> { ... }
}
```

The documentation defines three terms; an implementation is correct when it keeps them true.

**Currently allocated.** A block is currently allocated from the moment an allocating method
returns it until it is invalidated. The implementor must keep it pointing at valid memory for
that whole time, and must not read, write or free it.

**Invalidated.** A block stops being allocated when:

- it is passed to `deallocate`, or to `grow`, `grow_zeroed` or `shrink` and that call returns
  `Ok` (the old pointer is dead even if the block did not move); or
- for every allocator the block belongs to, one of these has happened: the allocator's destructor
  ran, the allocator was changed through a public `&mut` method, or a lifetime in the allocator's
  type ended.

The second rule is what makes arenas sound. `Vec<T, &'a Arena>` carries the lifetime `'a` in its
allocator type, so the arena cannot be reset (`&mut self`) or dropped while the vector exists,
and when `'a` ends the blocks are invalid by definition. It also has a consequence for the
implementor: **a safe method that takes `&self` must never invalidate a block.**

**Equivalent allocators.** Two allocator values are equivalent when a block from one may be
freed through the other. `&A` and `&mut A` are equivalent to `A`; a `Box`, `Rc` or `Arc` of an
allocator is equivalent to the allocator inside; all `Global` values are equivalent, and all
`System` values. Moving an allocator does not change what it is equivalent to. That last rule is
why the documentation says an allocator that stores its memory inline (`MyAlloc([u8; N])`)
cannot be sound unless it is pinned or otherwise immovable: moving it would move the blocks.
Keep the memory behind a pointer and hand out `&A`.

The remaining requirements:

- **No unwinding** from any method, and none from dropping the allocator.
- **Blocks are disjoint**, and a block of size `n` at address `p` satisfies `p + n <= usize::MAX`.
- **The returned slice may be longer than requested.** Its length is the real size of the block,
  and the caller may later pass any size between the requested and the returned one to
  `deallocate`. The documentation recommends reporting an excess only when that is cheap.
- **Zero-sized layouts are legal** and must be answered with a non-null, aligned pointer.
- **`grow` and `shrink` may change the alignment** (`new_layout.align()` need not equal the old
  one). On `Err` the old block must be untouched and still valid.
- **Failure is `Err(AllocError)`.** Returning it on exhaustion is encouraged, not required.

A complete implementation that enforces a byte budget on top of `System`:

```rust
use std::alloc::{AllocError, Allocator, Layout, System};
use std::cell::Cell;
use std::ptr::NonNull;

/// Hands out memory from `System` until `limit` bytes are live, then refuses.
///
/// Use it by reference: `Vec::new_in(&budget)`. A reference to an allocator is itself an
/// allocator, equivalent to the one it points at, and the borrow keeps the budget alive for
/// as long as any collection uses it.
struct Budget {
    limit: usize,
    live: Cell<usize>,
}

impl Budget {
    const fn new(limit: usize) -> Self {
        Self {
            limit,
            live: Cell::new(0),
        }
    }

    fn live_bytes(&self) -> usize {
        self.live.get()
    }

    fn charge(&self, bytes: usize) -> Result<(), AllocError> {
        let live = self.live.get().checked_add(bytes).ok_or(AllocError)?;
        if live > self.limit {
            return Err(AllocError);
        }
        self.live.set(live);
        Ok(())
    }

    fn refund(&self, bytes: usize) {
        self.live.set(self.live.get() - bytes);
    }
}

// SAFETY: every block comes from `System` and is returned to `System` with the layout it
// was requested with, so it stays valid until it is deallocated; `Budget` holds no memory
// of its own, so moving or dropping it invalidates nothing. The methods do not unwind:
// `charge` uses checked arithmetic and `refund` only subtracts what `charge` added.
unsafe impl Allocator for Budget {
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        self.charge(layout.size())?;
        // `System` accepts zero-sized layouts through this trait.
        let block = System
            .allocate(layout)
            .inspect_err(|_| self.refund(layout.size()))?;
        // Report exactly the requested size, so that the accounting in `deallocate` and
        // `grow` can use the caller's layout.
        Ok(NonNull::slice_from_raw_parts(
            block.cast::<u8>(),
            layout.size(),
        ))
    }

    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout) {
        // SAFETY: the caller guarantees that `ptr` is a live block of this allocator and
        // that `layout` fits it; the block came from `System` with that layout.
        unsafe { System.deallocate(ptr, layout) };
        self.refund(layout.size());
    }

    unsafe fn grow(
        &self,
        ptr: NonNull<u8>,
        old_layout: Layout,
        new_layout: Layout,
    ) -> Result<NonNull<[u8]>, AllocError> {
        let extra = new_layout.size() - old_layout.size();
        self.charge(extra)?;
        // SAFETY: the caller guarantees that `ptr` is live, that `old_layout` fits it and
        // that `new_layout.size() >= old_layout.size()`.
        let block = unsafe { System.grow(ptr, old_layout, new_layout) }
            .inspect_err(|_| self.refund(extra))?;
        Ok(NonNull::slice_from_raw_parts(
            block.cast::<u8>(),
            new_layout.size(),
        ))
    }

    unsafe fn shrink(
        &self,
        ptr: NonNull<u8>,
        old_layout: Layout,
        new_layout: Layout,
    ) -> Result<NonNull<[u8]>, AllocError> {
        // SAFETY: the caller guarantees that `ptr` is live, that `old_layout` fits it and
        // that `new_layout.size() <= old_layout.size()`.
        let block = unsafe { System.shrink(ptr, old_layout, new_layout) }?;
        self.refund(old_layout.size() - new_layout.size());
        Ok(NonNull::slice_from_raw_parts(
            block.cast::<u8>(),
            new_layout.size(),
        ))
    }
}

fn main() {
    let budget = Budget::new(4096);

    // `Vec<T, A>` and `Box<T, A>` take the allocator as a second type parameter.
    let mut ticks: Vec<u64, &Budget> = Vec::with_capacity_in(256, &budget);
    assert_eq!(budget.live_bytes(), 2048);
    ticks.extend(0..256);

    let boxed: Box<[u8; 1024], &Budget> = Box::new_in([0; 1024], &budget);
    assert_eq!(budget.live_bytes(), 3072);

    // Past the budget the allocator returns `AllocError`. `try_reserve` reports it;
    // `push` would call `handle_alloc_error`, which aborts the process by default.
    assert!(ticks.try_reserve(1).is_err());
    assert_eq!(ticks.len(), 256);
    assert_eq!(budget.live_bytes(), 3072);

    drop(boxed);
    ticks.shrink_to(16);
    drop(ticks);
    assert_eq!(budget.live_bytes(), 0);
}
```

Notes on the example:

- It is used as `&Budget`. The collection borrows the allocator, so the borrow checker stops the
  budget from being dropped first.
- `Budget` contains a `Cell`, so it is not `Sync`, and a `Vec<T, &Budget>` cannot be sent to
  another thread. A budget shared between threads needs an `AtomicUsize` and a compare-and-swap
  loop in `charge`.
- `grow` and `shrink` are overridden so that `System` can resize in place and the accounting
  follows the size change. With the provided methods the program would still be correct.
- The subtraction in `refund` cannot underflow as long as callers keep their side of the
  contract. A caller that breaks it has already caused undefined behaviour.

## When allocation fails

- `handle_alloc_error(layout)` is what callers are told to use when they want to stop on an
  allocation failure, and the infallible operations of the standard collections (`push`,
  `Box::new`, `with_capacity_in`) end there. It never returns. With `std` linked the default
  prints a message and **aborts the process**; without `std` it panics. The documentation warns
  that a future version may panic by default. The hook that changes it, `set_alloc_error_hook`,
  is unstable.
- A service that must survive hitting a budget uses the fallible calls on the paths that can
  grow: `Vec::try_reserve`, `try_reserve_exact`, `String::try_reserve`, `HashMap::try_reserve`
  (stable since 1.57). They return `TryReserveError` and leave the collection unchanged.
  `Box::try_new` is still unstable in 1.100.
- For a latency-critical service the better design is to make failure impossible on the hot
  path: reserve every buffer, pool and arena at start-up, and treat growth after start-up as a
  defect that the allocation test catches (`hidden-allocations.md`).

## Older toolchains: `allocator-api2`

For a `rust-version` below 1.100, the `allocator-api2` crate mirrors the API on stable Rust
(MSRV 1.64): its own `Allocator` trait, `Global`, `Box<T, A>` and `Vec<T, A>`.

```rust
// allocator-api2 0.2: the same shapes as `std::alloc::Allocator`, for toolchains before 1.100.
use allocator_api2::alloc::{AllocError, Allocator, Global, Layout};
use allocator_api2::boxed::Box;
use allocator_api2::vec::Vec;
use std::cell::Cell;
use std::ptr::NonNull;

/// Counts the allocations that pass through it and forwards them to the global allocator.
#[derive(Default)]
struct Counted {
    allocations: Cell<usize>,
}

// SAFETY: every call is forwarded unchanged to `Global`, which upholds the contract; the
// counter holds no memory.
unsafe impl Allocator for Counted {
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        self.allocations.set(self.allocations.get() + 1);
        Global.allocate(layout)
    }

    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout) {
        // SAFETY: the caller guarantees that `ptr` is a live block of this allocator and
        // that `layout` fits it; the block came from `Global`.
        unsafe { Global.deallocate(ptr, layout) }
    }
}

fn main() {
    let counted = Counted::default();

    let mut ids: Vec<u32, &Counted> = Vec::with_capacity_in(8, &counted);
    ids.extend_from_slice(&[1, 2, 3]);
    let boxed: Box<u64, &Counted> = Box::new_in(7, &counted);

    assert_eq!(ids.iter().sum::<u32>(), 6);
    assert_eq!(*boxed, 7);
    assert_eq!(counted.allocations.get(), 2);
}
```

What to know before depending on it (crates.io, docs.rs and its README, 2026-11-26, re-checked
on 2026-12-07):

- Two lines are published. 0.4.0 (December 2025) is the highest version; 0.2.22 was released on
  2026-11-26, so 0.2 is still maintained. The example was compiled against 0.2.21, and on
  2026-12-07 against 0.2.22, the versions on the Playground on those days. A crate built against 0.2 and one built against 0.4 see two different
  `Allocator` traits, so check which line each dependency uses.
- **Its `Allocator` is not `std::alloc::Allocator`.** A type that implements one does not
  implement the other, and `allocator_api2::vec::Vec` is not `std::vec::Vec`. The README says the
  crate will become 1.0 and re-export the standard items once the standard API is stable; no 1.0
  is published yet.
- `bumpalo::Bump` implements the `allocator-api2` trait when bumpalo's `allocator-api2` feature
  is on. Its `allocator_api` feature is documented as nightly-only. With default features,
  `Vec<u32, &Bump>` using the standard `Vec` was compiled on stable 1.100.0 with bumpalo 3.20.3
  and rejected (E0277: `Bump` does not implement `Allocator`).

For a library that must work on both sides of 1.100, write the allocator once and implement both
traits for it, each behind a Cargo feature.
