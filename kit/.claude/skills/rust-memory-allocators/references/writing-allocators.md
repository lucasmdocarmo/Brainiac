# Writing arena, pool, slab and stack allocators

Four allocators, each a complete program with a safe public API. Read `allocator-traits.md`
first for the contracts they rely on, and `crates.md` before writing one at all: a maintained
crate exists for each shape.

Every program here was built and run on the Rust Playground (stable 1.100.0, edition 2024, and
again on 1.100.1 on 2026-12-07), is clean under Clippy 0.1.100 and unchanged by rustfmt, and the
three that contain `unsafe` were run under Miri (nightly 1.102) with Stacked Borrows and with
Tree Borrows without a finding. They are teaching implementations:
single-threaded, fixed capacity, no growth.

## Which shape for which lifetime pattern

| Shape | Frees | Fits | Cost and limit |
|---|---|---|---|
| Arena (bump) | Everything at once | Many objects of mixed types that die together: one request, one parse, one frame | No destructors run. One long-lived object keeps the whole arena. |
| Stack | In reverse order of scopes | Nested phases with scratch space | Same as the arena, and data cannot outlive its scope. |
| Pool | One slot at a time, any order | Many values of one type with independent lifetimes and a known maximum | Fixed capacity; the caller must handle "full". |
| Slab | One slot at a time, by key | Values referred to from several places (connections, orders, timers) | A key lookup instead of a pointer; a generation check per access. |

The common point: each takes its memory once, at start-up, and after that an allocation is a few
arithmetic operations with no system call, no lock and no path into a general-purpose
allocator. The work per call is fixed and does not depend on the history of the heap, which is
the property a latency-critical path needs. What is given up is generality: each shape fits one lifetime
pattern, and a mismatch shows up as memory that cannot be reclaimed.

## Design rules that keep the API sound

1. **Tie every handed-out reference to a borrow of the allocator.** `fn alloc(&self, ..) -> &mut T`
   borrows the arena shared for as long as the reference lives.
2. **Put every operation that invalidates memory behind `&mut self`.** `reset` and `drop` then
   cannot run while a reference or a collection still borrows the allocator. The compiler does
   the proof; no run-time check is needed.
3. **Keep the memory behind a pointer.** The allocator value can then be moved without moving the
   blocks (`allocator-traits.md`, "Equivalent allocators").
4. **Return `Option` or `Result` when full.** A fixed-capacity allocator that panics or aborts on
   exhaustion moves the failure to the worst moment. Give the value back (`Result<_, T>`) so
   that the caller can apply back-pressure.
5. **No arithmetic that can overflow, no indexing that can fail** inside an `Allocator` or
   `GlobalAlloc` method: they must not unwind.
6. **Derive pointers from the block's own pointer** (`start.add(offset)`), never from an integer
   cast. Take addresses with `ptr.addr()` (Rust 1.84) for the alignment arithmetic only. The
   pointer keeps its provenance, and the code has no integer-to-pointer cast for Miri's
   `-Zmiri-strict-provenance` to reject.
7. **Decide what happens to destructors** and say it in the documentation. An arena that does not
   run `Drop` leaks whatever its values own (a `String` inside an arena-allocated struct leaks
   its heap buffer). Leaking is safe, and it is still a bug when it grows.
8. **Leave `Send` and `Sync` to the compiler** until a design needs them. The types below contain
   `Cell` or `NonNull`, so they are not `Sync` and cannot be shared between threads by accident.

## Arena (bump allocator)

One block, one offset. It also implements `std::alloc::Allocator` (Rust 1.100), so a standard
`Vec` or `Box` can live in it.

```rust
use std::alloc::{self, AllocError, Allocator, Layout};
use std::cell::Cell;
use std::ptr::NonNull;

/// A bump arena over one fixed block of memory.
///
/// Allocation moves an offset forward; nothing is freed until `reset` or drop. The block
/// never grows, so after construction the arena makes no call to the global allocator.
/// Values placed in the arena are not dropped.
pub struct Arena {
    /// Start of the block. Allocated in `with_capacity`, freed in `drop`.
    start: NonNull<u8>,
    /// The layout the block was allocated with; its size is the capacity.
    block: Layout,
    /// Bytes handed out so far. Invariant: `used <= block.size()`.
    used: Cell<usize>,
}

impl Arena {
    /// Alignment of the block itself. Requests with a larger alignment still work: `bump`
    /// aligns every request inside the block.
    const BLOCK_ALIGN: usize = 64;

    /// Creates an arena with room for `bytes` bytes.
    ///
    /// # Panics
    ///
    /// Panics if `bytes` is 0 or too large for a `Layout`.
    #[must_use]
    pub fn with_capacity(bytes: usize) -> Self {
        assert!(bytes > 0, "an arena needs a non-zero capacity");
        let block = Layout::from_size_align(bytes, Self::BLOCK_ALIGN)
            .expect("the capacity overflows isize when rounded up to the block alignment");
        // SAFETY: `block` has a non-zero size, checked above.
        let start = unsafe { alloc::alloc(block) };
        let Some(start) = NonNull::new(start) else {
            alloc::handle_alloc_error(block);
        };
        Self {
            start,
            block,
            used: Cell::new(0),
        }
    }

    #[must_use]
    pub fn capacity(&self) -> usize {
        self.block.size()
    }

    #[must_use]
    pub fn used(&self) -> usize {
        self.used.get()
    }

    /// Frees everything at once. Needs `&mut self`, so the borrow checker proves that no
    /// reference into the arena, and no collection that uses it, is still alive.
    pub fn reset(&mut self) {
        self.used.set(0);
    }

    /// Reserves `layout.size()` bytes at `layout.align()`. Returns `None` when full.
    fn bump(&self, layout: Layout) -> Option<NonNull<u8>> {
        let base = self.start.as_ptr().addr();
        let unaligned = base.checked_add(self.used.get())?;
        let aligned = unaligned.checked_add(layout.align() - 1)? & !(layout.align() - 1);
        let offset = aligned - base;
        let end = offset.checked_add(layout.size())?;
        if end > self.block.size() {
            return None;
        }
        self.used.set(end);
        // SAFETY: `offset <= end <= block.size()`, so the result is inside the block or one
        // byte past its end, and it is derived from `start`, which keeps its provenance.
        Some(unsafe { self.start.add(offset) })
    }

    /// Moves `value` into the arena. Returns it back when the arena is full.
    ///
    /// The value's destructor will not run.
    ///
    /// # Errors
    ///
    /// Returns `Err(value)` when fewer than `size_of::<T>()` aligned bytes are left.
    #[expect(
        clippy::mut_from_ref,
        reason = "every call returns a different, disjoint block"
    )]
    pub fn alloc<T>(&self, value: T) -> Result<&mut T, T> {
        let Some(slot) = self.bump(Layout::new::<T>()) else {
            return Err(value);
        };
        let slot = slot.cast::<T>();
        // SAFETY: `slot` is aligned for `T` and has room for one `T` inside the block (or is
        // a dangling aligned pointer when `T` is zero-sized). No other reference covers these
        // bytes: `bump` never returns the same range twice between two resets, and `reset`
        // needs `&mut self`, which ends the lifetime of the reference returned here.
        unsafe {
            slot.write(value);
            Ok(&mut *slot.as_ptr())
        }
    }

    /// Copies `source` into the arena. Returns `None` when the arena is full.
    #[expect(
        clippy::mut_from_ref,
        reason = "every call returns a different, disjoint block"
    )]
    pub fn alloc_slice_copy<T: Copy>(&self, source: &[T]) -> Option<&mut [T]> {
        let slot = self.bump(Layout::for_value(source))?.cast::<T>();
        // SAFETY: `slot` is aligned for `T` and has room for `source.len()` values. The
        // source is a live slice, and it cannot overlap a block that was just reserved. After
        // the copy all `source.len()` values are initialised, and the range is exclusive to
        // the returned reference for the same reason as in `alloc`.
        unsafe {
            std::ptr::copy_nonoverlapping(source.as_ptr(), slot.as_ptr(), source.len());
            Some(std::slice::from_raw_parts_mut(slot.as_ptr(), source.len()))
        }
    }

    /// Copies `text` into the arena. Returns `None` when the arena is full.
    pub fn alloc_str(&self, text: &str) -> Option<&str> {
        let bytes = self.alloc_slice_copy(text.as_bytes())?;
        // The bytes are a copy of a `str`, so the conversion cannot fail.
        std::str::from_utf8(bytes).ok()
    }

    /// True when `[ptr, ptr + size)` is the most recent block handed out.
    fn is_last(&self, ptr: NonNull<u8>, size: usize) -> bool {
        let base = self.start.as_ptr().addr();
        ptr.as_ptr().addr().wrapping_add(size) == base + self.used.get()
    }
}

impl Drop for Arena {
    fn drop(&mut self) {
        // SAFETY: `start` was allocated in `with_capacity` with exactly `block` and is freed
        // only here.
        unsafe { alloc::dealloc(self.start.as_ptr(), self.block) }
    }
}

// SAFETY:
// - A block stays valid until it is invalidated: the memory is freed only in `drop`, and
//   offsets are reused only after `reset(&mut self)`. A collection uses the arena as
//   `&Arena`; that borrow rules out both while the collection lives.
// - Blocks are disjoint: `bump` only moves forward, and `deallocate` and `grow` move the
//   offset back or reuse the range only for the most recent block.
// - The memory is behind a pointer, so moving the `Arena` value moves no block.
// - No method unwinds: all arithmetic is checked or cannot overflow, as noted at each use.
unsafe impl Allocator for Arena {
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        // A zero-sized request reserves nothing and gets an aligned, non-null pointer.
        let ptr = self.bump(layout).ok_or(AllocError)?;
        Ok(NonNull::slice_from_raw_parts(ptr, layout.size()))
    }

    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout) {
        // Only the most recent block can be given back; others wait for `reset`.
        if self.is_last(ptr, layout.size()) {
            // `used >= layout.size()` because the block ends at `used`.
            self.used.set(self.used.get() - layout.size());
        }
    }

    unsafe fn grow(
        &self,
        ptr: NonNull<u8>,
        old_layout: Layout,
        new_layout: Layout,
    ) -> Result<NonNull<[u8]>, AllocError> {
        let extra = new_layout.size() - old_layout.size();
        let fits_in_place = self.is_last(ptr, old_layout.size())
            && ptr.as_ptr().addr() & (new_layout.align() - 1) == 0
            && self
                .used
                .get()
                .checked_add(extra)
                .is_some_and(|end| end <= self.block.size());
        if fits_in_place {
            // The last block grows where it is: no copy.
            self.used.set(self.used.get() + extra);
            return Ok(NonNull::slice_from_raw_parts(ptr, new_layout.size()));
        }
        let new_ptr = self.bump(new_layout).ok_or(AllocError)?;
        // SAFETY: the caller guarantees that `ptr` is a live block of at least
        // `old_layout.size()` bytes. `new_ptr` is a fresh block of at least that many bytes,
        // and a fresh block does not overlap a live one.
        unsafe { new_ptr.copy_from_nonoverlapping(ptr, old_layout.size()) };
        Ok(NonNull::slice_from_raw_parts(new_ptr, new_layout.size()))
    }
}

struct Order<'a> {
    symbol: &'a str,
    fills: Vec<u32, &'a Arena>,
}

/// One request: everything it allocates lives in `arena` and dies with the request.
fn handle(arena: &Arena, request: u32) {
    // Values of different types, one after another in the same block.
    let symbol = arena.alloc_str("EURUSD").expect("the arena has room");
    let header = arena
        .alloc((request, 0xABCD_u64))
        .expect("the arena has room");
    header.0 += 1;

    // A standard `Vec` that takes its memory from the arena. It is the most recent block
    // while it grows, so every growth extends it in place.
    let mut order = Order {
        symbol,
        fills: Vec::new_in(arena),
    };
    let start = arena.used();
    order.fills.extend(0..100);
    assert_eq!(
        arena.used() - start,
        order.fills.capacity() * size_of::<u32>()
    );
    assert_eq!(order.fills.iter().sum::<u32>(), 4950);
    assert_eq!(order.symbol, "EURUSD");
    assert_eq!(*header, (request + 1, 0xABCD));

    // Zero-sized values take no room.
    let before = arena.used();
    arena.alloc(()).expect("a zero-sized value always fits");
    assert_eq!(arena.used(), before);
}

fn main() {
    let mut arena = Arena::with_capacity(4096);

    for request in 0..3_u32 {
        handle(&arena, request);
        // Everything `handle` built borrowed the arena and is gone, so the arena can be
        // reset. While an `Order` is alive this call does not compile (E0502).
        arena.reset();
        assert_eq!(arena.used(), 0);
    }

    // A full arena refuses; it does not grow and does not abort.
    let small = Arena::with_capacity(64);
    assert!(small.alloc([0_u8; 65]).is_err());
    let mut bounded: Vec<u64, &Arena> = Vec::new_in(&small);
    assert!(bounded.try_reserve_exact(9).is_err());
    assert!(bounded.try_reserve_exact(8).is_ok());
}
```

What the example shows:

- **`reset` cannot be called too early.** With the body of `handle` written inline in the loop,
  so that `order` is still in scope at `arena.reset()`, the program is rejected with E0502
  (compiled to confirm): `order.fills` is a `Vec<u32, &Arena>` whose destructor uses the arena.
- **The last block grows in place.** `grow` checks whether the block being grown is the most
  recent one and, if so, only moves the offset. A `Vec` that is the only thing growing in the
  arena therefore never copies. If something else is allocated in between, the `Vec` moves to a
  fresh block and the old one stays occupied until `reset`: interleaved growth of several
  vectors wastes arena space. Reserve their capacity first.
- **`deallocate` gives back only the most recent block.** Everything else waits for `reset`.
- **Zero-sized requests** reserve nothing and return an aligned pointer inside the block (or one
  byte past its end), which is non-null.
- **Full means `Err`.** `try_reserve_exact` on the arena-backed `Vec` returns the error; `push`
  past the capacity would end in `handle_alloc_error` and abort. Size the arena from a
  measurement of the largest request, and treat exhaustion as a defect.

Extensions a production arena needs, and where to get them: growth by chaining blocks, a typed
`Box` that runs destructors, and string and vector types that live in the arena are in `bumpalo`
(`crates.md`). A thread-safe variant replaces the `Cell<usize>` with an `AtomicUsize` and a
compare-and-swap loop in `bump`; `reset` stays `&mut self`. A per-thread arena needs neither.

## Pool (fixed-size slots, free list)

All slots are allocated up front. The free list is a chain of indices, so taking and returning a
slot are both a couple of loads and stores.

```rust
use std::cell::{Cell, UnsafeCell};
use std::mem::MaybeUninit;
use std::ops::{Deref, DerefMut};

/// A pool of `capacity` slots for values of one type.
///
/// All memory is allocated in `new`. `insert` and the drop of a `Pooled` are O(1) and never
/// call the allocator. Free slots form a linked list threaded through `next_free`.
pub struct Pool<T> {
    /// A slot is initialised exactly while a `Pooled` handle with its index exists.
    slots: Box<[UnsafeCell<MaybeUninit<T>>]>,
    /// For a free slot, the index of the next free slot, or `NONE`.
    next_free: Box<[Cell<usize>]>,
    /// Head of the free list, or `NONE` when the pool is full.
    free_head: Cell<usize>,
    in_use: Cell<usize>,
}

const NONE: usize = usize::MAX;

impl<T> Pool<T> {
    /// Allocates a pool with `capacity` slots. This is the only allocation the pool makes.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let slots = (0..capacity)
            .map(|_| UnsafeCell::new(MaybeUninit::uninit()))
            .collect();
        // Slot `i` points at slot `i + 1`; the last one ends the list.
        let next_free = (0..capacity)
            .map(|i| Cell::new(if i + 1 < capacity { i + 1 } else { NONE }))
            .collect();
        let free_head = Cell::new(if capacity == 0 { NONE } else { 0 });
        Self {
            slots,
            next_free,
            free_head,
            in_use: Cell::new(0),
        }
    }

    #[must_use]
    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    #[must_use]
    pub fn in_use(&self) -> usize {
        self.in_use.get()
    }

    /// Moves `value` into a free slot.
    ///
    /// # Errors
    ///
    /// Returns `Err(value)` when every slot is in use. The pool never grows.
    pub fn insert(&self, value: T) -> Result<Pooled<'_, T>, T> {
        let index = self.free_head.get();
        if index == NONE {
            return Err(value);
        }
        self.free_head.set(self.next_free[index].get());
        self.in_use.set(self.in_use.get() + 1);
        // SAFETY: `index` came off the free list, so no `Pooled` refers to this slot and no
        // reference into it exists. Writing through the `UnsafeCell` is therefore exclusive.
        unsafe { (*self.slots[index].get()).write(value) };
        Ok(Pooled { pool: self, index })
    }
}

/// A value that lives in a `Pool`. Dropping it drops the value and frees the slot.
pub struct Pooled<'pool, T> {
    pool: &'pool Pool<T>,
    index: usize,
}

impl<T> Deref for Pooled<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        // SAFETY: the slot was initialised by `insert` and stays initialised until this
        // handle drops. Only this handle reaches the slot, and it is borrowed shared here.
        unsafe { (*self.pool.slots[self.index].get()).assume_init_ref() }
    }
}

impl<T> DerefMut for Pooled<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: as in `deref`; the handle is borrowed exclusively, and it is the only
        // path to the slot, so the `&mut T` is unique.
        unsafe { (*self.pool.slots[self.index].get()).assume_init_mut() }
    }
}

impl<T> Drop for Pooled<'_, T> {
    fn drop(&mut self) {
        // SAFETY: the slot is initialised (see `deref`) and nothing refers to it once this
        // handle is being dropped. After this line the slot counts as uninitialised again.
        unsafe { (*self.pool.slots[self.index].get()).assume_init_drop() };
        self.pool.next_free[self.index].set(self.pool.free_head.get());
        self.pool.free_head.set(self.index);
        self.pool.in_use.set(self.pool.in_use.get() - 1);
    }
}

struct Message {
    sequence: u64,
    payload: Vec<u8>,
}

fn main() {
    let pool: Pool<Message> = Pool::new(2);

    let mut first = pool
        .insert(Message {
            sequence: 1,
            payload: vec![1, 2, 3],
        })
        .unwrap_or_else(|_| unreachable!("the pool is empty"));
    let second = pool
        .insert(Message {
            sequence: 2,
            payload: Vec::new(),
        })
        .unwrap_or_else(|_| unreachable!("one slot is left"));
    first.payload.push(4);
    assert_eq!(
        (first.sequence, first.payload.len(), second.sequence),
        (1, 4, 2)
    );

    // Full: the value comes back to the caller, who decides what back-pressure means.
    let rejected = pool.insert(Message {
        sequence: 3,
        payload: Vec::new(),
    });
    assert!(rejected.is_err_and(|message| message.sequence == 3));
    assert_eq!(pool.in_use(), 2);

    // Dropping a handle runs `Message`'s destructor and frees the slot for reuse.
    drop(first);
    assert_eq!(pool.in_use(), 1);
    let third = pool.insert(Message {
        sequence: 4,
        payload: Vec::new(),
    });
    assert!(third.is_ok());
    assert_eq!(pool.in_use(), pool.capacity());
}
```

What the example shows:

- **The handle is the proof of ownership.** A slot is initialised exactly while its `Pooled`
  exists. `Deref` and `DerefMut` borrow the handle, so the usual borrow rules apply to the value.
- **Dropping the handle drops the value and frees the slot**, unlike the arena. `mem::forget` on
  a handle leaks one slot until the pool is dropped; that is safe, and it shrinks the pool.
- **The pool cannot be dropped while a handle exists**: the handle borrows it.
- **The free list is last-in, first-out**: the slot freed most recently is reused first.

Variations: for use across threads, give each thread its own pool, or use a lock-free
fixed-capacity queue of free indices (`crossbeam_queue::ArrayQueue`). A pool of reusable buffers
(as opposed to a pool of slots) is in `preallocation.md`.

## Slab (stable keys, generation check)

This one needs no `unsafe` at all: the storage is a `Vec` of an enum. What it adds over an index
into a `Vec` is the generation, which turns a use-after-free into a `None`.

```rust
#![forbid(unsafe_code)]

/// A key into a `Slab`. It names a slot and the generation of the value it was issued for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
    index: u32,
    generation: u32,
}

enum Slot<T> {
    Occupied {
        generation: u32,
        value: T,
    },
    /// `generation` is the one the next value stored here will get.
    Vacant {
        generation: u32,
        next_free: Option<u32>,
    },
}

/// Storage for values of one type, addressed by `Key`.
///
/// A removed value's slot is reused, and the slot's generation goes up by one at each
/// removal, so a key that outlived its value is detected (`get` returns `None`) and never
/// reaches the value that replaced it.
pub struct Slab<T> {
    slots: Vec<Slot<T>>,
    free_head: Option<u32>,
    len: usize,
}

impl<T> Slab<T> {
    /// Reserves room for `capacity` values. Inserting more than that reallocates.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            slots: Vec::with_capacity(capacity),
            free_head: None,
            len: 0,
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[must_use]
    pub fn capacity(&self) -> usize {
        self.slots.capacity()
    }

    /// Stores `value` and returns its key. Returns `None` when 2^32 slots are in use.
    pub fn insert(&mut self, value: T) -> Option<Key> {
        let key = if let Some(index) = self.free_head {
            let slot = &mut self.slots[index as usize];
            let Slot::Vacant {
                generation,
                next_free,
            } = *slot
            else {
                unreachable!("the free list only links vacant slots");
            };
            self.free_head = next_free;
            *slot = Slot::Occupied { generation, value };
            Key { index, generation }
        } else {
            let index = u32::try_from(self.slots.len()).ok()?;
            self.slots.push(Slot::Occupied {
                generation: 0,
                value,
            });
            Key {
                index,
                generation: 0,
            }
        };
        self.len += 1;
        Some(key)
    }

    #[must_use]
    pub fn get(&self, key: Key) -> Option<&T> {
        match self.slots.get(key.index as usize)? {
            Slot::Occupied { generation, value } if *generation == key.generation => Some(value),
            Slot::Occupied { .. } | Slot::Vacant { .. } => None,
        }
    }

    pub fn get_mut(&mut self, key: Key) -> Option<&mut T> {
        match self.slots.get_mut(key.index as usize)? {
            Slot::Occupied { generation, value } if *generation == key.generation => Some(value),
            Slot::Occupied { .. } | Slot::Vacant { .. } => None,
        }
    }

    /// Removes and returns the value for `key`, or `None` when the key is stale.
    pub fn remove(&mut self, key: Key) -> Option<T> {
        let slot = self.slots.get_mut(key.index as usize)?;
        if !matches!(slot, Slot::Occupied { generation, .. } if *generation == key.generation) {
            return None;
        }
        // A slot whose generation counter is used up is retired: it keeps `next_free: None`
        // and is not linked into the free list, so no key is ever issued twice.
        let next_generation = key.generation.checked_add(1);
        let vacant = Slot::Vacant {
            generation: next_generation.unwrap_or(u32::MAX),
            next_free: if next_generation.is_some() {
                self.free_head
            } else {
                None
            },
        };
        let Slot::Occupied { value, .. } = std::mem::replace(slot, vacant) else {
            unreachable!("checked above");
        };
        if next_generation.is_some() {
            self.free_head = Some(key.index);
        }
        self.len -= 1;
        Some(value)
    }
}

fn main() {
    let mut connections: Slab<String> = Slab::with_capacity(1024);
    let capacity = connections.capacity();

    let alice = connections
        .insert("alice".to_owned())
        .expect("the slab has room");
    let bob = connections
        .insert("bob".to_owned())
        .expect("the slab has room");
    assert_eq!(connections.get(alice).map(String::as_str), Some("alice"));

    // Removing frees the slot. The old key is now stale.
    assert_eq!(connections.remove(alice).as_deref(), Some("alice"));
    assert!(connections.get(alice).is_none());
    assert!(connections.remove(alice).is_none());

    // The slot is reused, but with a new generation: the stale key still finds nothing.
    let carol = connections
        .insert("carol".to_owned())
        .expect("the slab has room");
    assert_eq!(carol.index, alice.index);
    assert_ne!(carol, alice);
    assert!(connections.get(alice).is_none());
    assert_eq!(connections.get(carol).map(String::as_str), Some("carol"));

    if let Some(name) = connections.get_mut(bob) {
        name.push_str("-2");
    }
    assert_eq!(connections.get(bob).map(String::as_str), Some("bob-2"));
    assert_eq!(connections.len(), 2);
    assert!(!connections.is_empty());
    // Churn below the reserved size never reallocated the slot array.
    assert_eq!(connections.capacity(), capacity);
}
```

What the example shows:

- **A key is `Copy` and carries no lifetime**, so it can be stored in other structures, sent
  between tasks and kept in a timer wheel. That is the point: it replaces `Rc<RefCell<T>>` and
  pointer graphs in hot code.
- **A stale key is detected.** After `remove`, the slot's generation is one higher than the
  key's. The check costs one comparison per access.
- **A slot whose generation counter is exhausted is retired**, not reused, so no key value is
  ever issued twice. With 32 bits that takes 2^32 removals from the same slot.
- **Pre-size it.** `with_capacity` reserves the slot array; inserting beyond it reallocates and
  moves every slot. Keys stay valid across that move because they are indices, not pointers.

The `slab` crate is this without generations; `slotmap` is this with them (`crates.md`).

## Stack allocator (scoped frames)

A stack allocator releases memory when a scope ends. The safe API problem is to stop a reference
from leaving its scope, and to stop an outer scope from allocating while an inner one is open.
Both are solved with types, the same way `std::thread::scope` does it: the closure is generic
over a lifetime it cannot name outside.

```rust
use std::alloc::{self, Layout};
use std::cell::Cell;
use std::ptr::NonNull;

/// A stack allocator: memory is released in the reverse order of the scopes that took it.
///
/// One fixed block; `scope` runs a closure with a `Frame`, and everything the frame
/// allocated is released when the closure returns. Frames nest. Values are not dropped.
pub struct Stack {
    /// Start of the block. Allocated in `with_capacity`, freed in `drop`.
    start: NonNull<u8>,
    /// The layout the block was allocated with; its size is the capacity.
    block: Layout,
    /// Offset of the first free byte. Invariant: `top <= block.size()`.
    top: Cell<usize>,
}

/// The right to allocate from a `Stack` until the enclosing `scope` call returns.
///
/// References handed out by a frame carry the lifetime `'frame`, which is chosen by
/// `scope` and cannot be named outside the closure. That is what keeps them from escaping.
pub struct Frame<'frame> {
    stack: &'frame Stack,
}

/// Puts the top of the stack back when a scope ends, also when the closure panics.
struct Rewind<'a> {
    stack: &'a Stack,
    mark: usize,
}

impl Drop for Rewind<'_> {
    fn drop(&mut self) {
        self.stack.top.set(self.mark);
    }
}

impl Stack {
    const BLOCK_ALIGN: usize = 64;

    /// Creates a stack with room for `bytes` bytes.
    ///
    /// # Panics
    ///
    /// Panics if `bytes` is 0 or too large for a `Layout`.
    #[must_use]
    pub fn with_capacity(bytes: usize) -> Self {
        assert!(bytes > 0, "a stack needs a non-zero capacity");
        let block = Layout::from_size_align(bytes, Self::BLOCK_ALIGN)
            .expect("the capacity overflows isize when rounded up to the block alignment");
        // SAFETY: `block` has a non-zero size, checked above.
        let start = unsafe { alloc::alloc(block) };
        let Some(start) = NonNull::new(start) else {
            alloc::handle_alloc_error(block);
        };
        Self {
            start,
            block,
            top: Cell::new(0),
        }
    }

    #[must_use]
    pub fn used(&self) -> usize {
        self.top.get()
    }

    /// Runs `body` with a frame. Everything the frame allocates is released on return.
    ///
    /// `&mut self` means no other scope of this stack is open, so the frame starts where
    /// the stack is empty of live references.
    pub fn scope<R>(&mut self, body: impl for<'frame> FnOnce(&mut Frame<'frame>) -> R) -> R {
        let _rewind = Rewind {
            stack: self,
            mark: self.top.get(),
        };
        body(&mut Frame { stack: self })
    }
}

impl Drop for Stack {
    fn drop(&mut self) {
        // SAFETY: `start` was allocated in `with_capacity` with exactly `block` and is freed
        // only here.
        unsafe { alloc::dealloc(self.start.as_ptr(), self.block) }
    }
}

impl<'frame> Frame<'frame> {
    /// Bytes of the stack in use, by this frame and every frame below it.
    #[must_use]
    pub fn used(&self) -> usize {
        self.stack.top.get()
    }

    /// Moves `value` onto the stack. The reference lives as long as the frame's scope.
    ///
    /// The value's destructor will not run.
    ///
    /// # Errors
    ///
    /// Returns `Err(value)` when the stack is full.
    pub fn alloc<T>(&self, value: T) -> Result<&'frame mut T, T> {
        let stack = self.stack;
        let layout = Layout::new::<T>();
        let base = stack.start.as_ptr().addr();
        let fit = base
            .checked_add(stack.top.get())
            .and_then(|unaligned| unaligned.checked_add(layout.align() - 1))
            .map(|rounded| (rounded & !(layout.align() - 1)) - base)
            .and_then(|offset| Some((offset, offset.checked_add(layout.size())?)))
            .filter(|&(_, end)| end <= stack.block.size());
        let Some((offset, end)) = fit else {
            return Err(value);
        };
        stack.top.set(end);
        // SAFETY: `offset <= end <= block.size()`, so the pointer is inside the block or one
        // byte past its end, derived from `start`, and aligned for `T`.
        let slot = unsafe { stack.start.add(offset) }.cast::<T>();
        // SAFETY: the bytes `offset..end` are above the mark of every open scope, so no
        // live reference covers them. They are reused only after the scope that owns this
        // frame has returned, and `'frame` ends before that.
        unsafe {
            slot.write(value);
            Ok(&mut *slot.as_ptr())
        }
    }

    /// Runs `body` with a nested frame. What it allocates is released when it returns;
    /// what this frame allocated before stays valid and may be used inside `body`.
    ///
    /// `&mut self` keeps this frame from allocating while the nested one is open.
    pub fn scope<R>(&mut self, body: impl for<'inner> FnOnce(&mut Frame<'inner>) -> R) -> R {
        let _rewind = Rewind {
            stack: self.stack,
            mark: self.stack.top.get(),
        };
        body(&mut Frame { stack: self.stack })
    }
}

fn main() {
    let mut stack = Stack::with_capacity(1024);

    let total = stack.scope(|outer| {
        let prices = outer
            .alloc([101_u32, 102, 103])
            .expect("the stack has room");
        let after_outer = outer.used();

        // A nested scope: its scratch space is released when it returns, and it can still
        // read and write what the outer frame allocated.
        let sum = outer.scope(|inner| {
            let scratch = inner.alloc([0_u64; 16]).expect("the stack has room");
            for (slot, price) in scratch.iter_mut().zip(prices.iter()) {
                *slot = u64::from(*price) * 2;
            }
            prices[0] = 0;
            scratch.iter().sum::<u64>()
            // Returning `scratch` itself does not compile: its lifetime cannot leave the
            // closure.
        });
        assert_eq!(outer.used(), after_outer);
        assert_eq!(prices[0], 0);

        // The released space is reused by the next nested scope.
        outer.scope(|inner| {
            inner.alloc(0_u8).expect("the stack has room");
            assert_eq!(inner.used(), after_outer + 1);
        });

        // A full stack refuses.
        assert!(outer.alloc([0_u8; 2048]).is_err());
        sum
    });

    assert_eq!(total, (101 + 102 + 103) * 2);
    assert_eq!(stack.used(), 0);
}
```

Why the API is sound, with the checks that were compiled to confirm it (stable 1.100.0):

- **A reference cannot leave its scope.** `scope` takes `impl for<'frame> FnOnce(&mut Frame<'frame>) -> R`.
  The return type `R` is chosen outside the closure and cannot mention `'frame`. Returning
  `outer.alloc(7_u32).ok()` from a scope is rejected ("lifetime may not live long enough").
- **An inner reference cannot be stored in an outer variable.** Assigning the result of
  `inner.alloc(..)` to a variable declared in the outer closure is rejected with E0521.
- **The outer frame cannot allocate while an inner one is open.** `Frame::scope` takes
  `&mut self`; calling `outer.alloc` inside the inner closure is rejected with E0502. Without
  this rule the outer allocation would sit above the inner frame's mark and be released with it.
- **The outer frame's earlier allocations stay usable inside**, because they borrow the lifetime
  `'frame`, not the `Frame` value. The example reads and writes `prices` from the nested scope.
- **A panic in the closure still rewinds**, through the `Rewind` guard's destructor.

## Testing an allocator

1. **Miri on every path.** The user runs `cargo +nightly miri test` (it needs the nightly Miri
   component). Miri detects out-of-bounds and use-after-free accesses, reads of uninitialised
   memory, misaligned accesses and references, violations of the aliasing rules (Stacked Borrows
   by default, Tree Borrows with `-Zmiri-tree-borrows`; both are marked experimental in its
   README), data races, and memory still allocated at exit. Flags go in `MIRIFLAGS`:
   `-Zmiri-strict-provenance` rejects integer-to-pointer casts, and
   `-Zmiri-symbolic-alignment-check` rejects a pointer that is aligned only by chance.
   Miri finds a bug only on a path the tests execute.
2. **Tests for the edges**: zero-sized types, alignments larger than the block's, a request of
   exactly the remaining space, one byte more, the full case, and reuse after `reset` or after a
   slot is freed.
3. **Tests that must not compile.** The API's safety is a property of the type system, so test
   it there: doc tests marked `compile_fail`, or the `trybuild` crate, which also compares the
   compiler's message. A `compile_fail` test passes on any error, a typing mistake included, so
   keep each one minimal. The three rejected programs in the stack section are such tests.
4. **A property test** that runs random sequences of allocate and free against a model (a
   `HashMap` of live blocks) and checks that live blocks never overlap and keep their contents.
   `proptest` is the usual crate; run a reduced number of cases under Miri.
5. **An allocation-count test** proving that the allocator makes no call to the global allocator
   after construction (`hidden-allocations.md`).
6. **A benchmark against the allocator it replaces**, under the service's real allocation
   pattern and thread count, reporting the latency distribution and not only the mean. A custom
   allocator that is not measurably better is only risk (`.claude/rules/rust/performance.md`).
