# Two complete unsafe abstractions

A growable buffer in the shape of `Vec<T>`, and an intrusive doubly linked list whose nodes
live in other people's stack frames. Each is a complete program that was built and run on
the Rust Playground (stable 1.100.1, edition 2024), is clean under Clippy 0.1.100, and is
clean under Miri (nightly) with Stacked Borrows and with Tree Borrows, including the paths
where a closure panics. Checked on 2026-11-30 against the `std::alloc`, `GlobalAlloc`,
`Layout`, `ptr`, `pin` and `Vec` documentation and the Rustonomicon's chapter on
implementing `Vec`.

They are teaching code. In a real code base, use `Vec`, `VecDeque` or a maintained crate;
the point here is the shape of the proof, which is the same for any unsafe type: invariants
written next to the fields, every `unsafe` block citing them, every path that foreign code
can interrupt made safe to leave, and a test that exercises those paths under Miri.

## 1. `MiniVec<T>`: a growable buffer

The obligations, and where the code meets each:

| Obligation | Where |
|---|---|
| Never allocate zero bytes (undefined behaviour for `GlobalAlloc::alloc`) | `grow` refuses zero-sized `T` (whose `cap` is `usize::MAX` from the start) and never requests a zero capacity |
| Never request more than `isize::MAX` bytes | `Layout::array` returns an error above that; `checked_mul` guards the doubling |
| Free with the layout used to allocate | `drop` rebuilds `Layout::array::<T>(cap)`, the same expression as in `grow` |
| Never use the old pointer after a successful `realloc` | it is overwritten in the same statement that checks the result |
| Handle allocation failure | `handle_alloc_error`, whose default with `std` prints a message and aborts |
| Count a slot only after it is initialised | `push` writes, then increments `len` |
| Move each value out exactly once | `pop` lowers `len` before reading the slot |
| Stay sound when a closure or a destructor panics | `retain`: leak amplification plus the `Backshift` guard |
| `Send`/`Sync` only when `T` allows it | `unsafe impl<T: Send> Send`, `unsafe impl<T: Sync> Sync` |
| A non-null, aligned pointer for empty and zero-sized cases | `NonNull::dangling()` |

No `PhantomData<T>` field: `NonNull<T>` already makes the type covariant in `T`, the
`Drop` impl already tells drop check that the `T`s may be used when dropping
(`references/drop-variance-panic-safety.md` section 3), and the auto traits are set by the
explicit `unsafe impl`s.

```rust
use std::alloc::{self, Layout};
use std::ops::{Deref, DerefMut};
use std::panic::{self, AssertUnwindSafe};
use std::ptr::{self, NonNull};

/// A growable buffer in the shape of `Vec<T>`, written to show each obligation.
pub struct MiniVec<T> {
    // Invariants that every `unsafe` block below relies on:
    // 1. If `T` is zero-sized or `cap == 0`, nothing is allocated and `ptr` is
    //    `NonNull::dangling()`. Otherwise `ptr` came from the global allocator with
    //    `Layout::array::<T>(cap)` and is owned by this value alone.
    // 2. `len <= cap`, and slots `0..len` hold initialised values of `T`.
    // 3. If `T` is zero-sized, `cap == usize::MAX`: no memory is ever needed.
    ptr: NonNull<T>,
    cap: usize,
    len: usize,
}

// SAFETY: a `MiniVec<T>` owns its `T`s, as `Vec<T>` does: moving it to another thread
// moves the values, and `&MiniVec<T>` hands out only `&T`.
unsafe impl<T: Send> Send for MiniVec<T> {}
// SAFETY: as above.
unsafe impl<T: Sync> Sync for MiniVec<T> {}

impl<T> MiniVec<T> {
    const IS_ZST: bool = size_of::<T>() == 0;

    #[must_use]
    pub const fn new() -> Self {
        let cap = if Self::IS_ZST { usize::MAX } else { 0 };
        Self {
            ptr: NonNull::dangling(),
            cap,
            len: 0,
        }
    }

    pub fn push(&mut self, value: T) {
        if self.len == self.cap {
            self.grow();
        }
        // SAFETY: `len < cap` now, so the slot is inside the allocation, or `T` is
        // zero-sized and the dangling pointer is valid for a zero-sized write. The slot
        // holds no value (invariant 2), and `write` does not drop what was there.
        unsafe { self.ptr.as_ptr().add(self.len).write(value) };
        // Only now does `len` claim the slot: initialised before it is counted.
        self.len += 1;
    }

    pub fn pop(&mut self) -> Option<T> {
        self.len = self.len.checked_sub(1)?;
        // SAFETY: slot `len` was initialised (it was below the old `len`) and is no
        // longer counted, so this read moves the value out exactly once.
        Some(unsafe { self.ptr.as_ptr().add(self.len).read() })
    }

    /// Keeps the elements for which `keep` returns `true`, in order.
    ///
    /// If `keep` (or a destructor) panics, the vector is left valid: the elements not yet
    /// visited are kept, nothing is dropped twice and nothing is read after it was moved.
    pub fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        /// Restores invariant 2 when dropped: on the normal path and while unwinding.
        struct Backshift<'a, T> {
            vec: &'a mut MiniVec<T>,
            processed: usize,
            deleted: usize,
            original_len: usize,
        }

        impl<T> Drop for Backshift<'_, T> {
            fn drop(&mut self) {
                let tail = self.original_len - self.processed;
                if self.deleted > 0 && tail > 0 {
                    let base = self.vec.ptr.as_ptr();
                    // SAFETY: slots `processed..original_len` are initialised and were
                    // not visited (only reached when unwinding); the destination starts
                    // `deleted` slots lower in the same allocation. `copy` allows overlap.
                    unsafe {
                        ptr::copy(
                            base.add(self.processed),
                            base.add(self.processed - self.deleted),
                            tail,
                        );
                    }
                }
                self.vec.len = self.original_len - self.deleted;
            }
        }

        let original_len = self.len;
        // While values are being moved, the vector claims none of them. If the guard
        // were lost (leaked), the remaining values would leak: safe, if wasteful.
        self.len = 0;
        let mut guard = Backshift {
            vec: self,
            processed: 0,
            deleted: 0,
            original_len,
        };
        while guard.processed < original_len {
            let base = guard.vec.ptr.as_ptr();
            // SAFETY: `processed < original_len`, so the slot is initialised and has
            // not been moved or dropped yet.
            let current = unsafe { &mut *base.add(guard.processed) };
            if keep(current) {
                if guard.deleted > 0 {
                    // SAFETY: the destination slot was emptied by an earlier deletion;
                    // the source is initialised and is not read again after this move.
                    unsafe {
                        ptr::copy_nonoverlapping(
                            current,
                            base.add(guard.processed - guard.deleted),
                            1,
                        )
                    };
                }
                guard.processed += 1;
            } else {
                // Count first: if the destructor panics, the guard skips this slot.
                guard.processed += 1;
                guard.deleted += 1;
                // SAFETY: the slot is initialised and, now counted as processed and
                // deleted, is never read or dropped again.
                unsafe { ptr::drop_in_place(current) };
            }
        }
        // `guard` drops here and sets the final length.
    }

    fn grow(&mut self) {
        // A zero-sized `T` has `cap == usize::MAX`: reaching here means `len` would
        // overflow, which is a bug in the caller, not an allocation failure.
        assert!(!Self::IS_ZST, "capacity overflow");
        let new_cap = if self.cap == 0 {
            4
        } else {
            self.cap.checked_mul(2).expect("capacity overflow")
        };
        // `Layout::array` refuses sizes above `isize::MAX`, as allocation requires.
        let new_layout = Layout::array::<T>(new_cap).expect("capacity overflow");
        let new_ptr = if self.cap == 0 {
            // SAFETY: `T` is not zero-sized and `new_cap > 0`: the size is non-zero.
            unsafe { alloc::alloc(new_layout) }
        } else {
            let old_layout = Layout::array::<T>(self.cap).expect("it was valid when allocated");
            // SAFETY: `ptr` was allocated by the global allocator with `old_layout`
            // (invariant 1); the new size is non-zero and fits `isize` (checked above).
            unsafe { alloc::realloc(self.ptr.as_ptr().cast(), old_layout, new_layout.size()) }
        };
        // On failure the old block is untouched and still owned; on success the old
        // pointer must not be used again, and is not: it is overwritten here.
        self.ptr =
            NonNull::new(new_ptr.cast()).unwrap_or_else(|| alloc::handle_alloc_error(new_layout));
        self.cap = new_cap;
    }
}

impl<T> Default for MiniVec<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Drop for MiniVec<T> {
    fn drop(&mut self) {
        // SAFETY: slots `0..len` are initialised (invariant 2) and dropped here once.
        unsafe { ptr::drop_in_place(ptr::slice_from_raw_parts_mut(self.ptr.as_ptr(), self.len)) };
        if !Self::IS_ZST && self.cap > 0 {
            let layout = Layout::array::<T>(self.cap).expect("it was valid when allocated");
            // SAFETY: allocated with exactly this layout by the global allocator, and
            // freed once, here.
            unsafe { alloc::dealloc(self.ptr.as_ptr().cast(), layout) };
        }
    }
}

impl<T> Deref for MiniVec<T> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        // SAFETY: `ptr` is non-null and aligned (allocated or dangling), slots `0..len`
        // are initialised, and `&self` keeps them from changing while the slice lives.
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr(), self.len) }
    }
}

impl<T> DerefMut for MiniVec<T> {
    fn deref_mut(&mut self) -> &mut [T] {
        // SAFETY: as in `deref`; `&mut self` makes the slice the only access path.
        unsafe { std::slice::from_raw_parts_mut(self.ptr.as_ptr(), self.len) }
    }
}

fn main() {
    let mut words = MiniVec::new();
    for word in ["a", "b", "c", "d", "e", "f"] {
        words.push(word.to_string());
    }
    words.retain(|w| w != "b");
    assert_eq!(&*words, ["a", "c", "d", "e", "f"]);
    assert_eq!(words.pop().as_deref(), Some("f"));

    // A panic in the predicate leaves a valid vector; under Miri, a double drop, a
    // use-after-move or a leak in this path would be reported.
    let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
        words.retain(|w| {
            assert_ne!(w, "d", "predicate failed");
            w != "a"
        });
    }));
    assert!(outcome.is_err());
    assert_eq!(&*words, ["c", "d", "e"]);

    let mut units = MiniVec::new();
    for _ in 0..1000 {
        units.push(());
    }
    assert_eq!(units.len(), 1000);
    assert_eq!(units.pop(), Some(()));
}
```

What the run under Miri established, and what it did not:

- The normal paths, the zero-sized path (1000 pushes of `()` without an allocation), and
  the panic in the middle of `retain` are free of undefined behaviour and of leaks on these
  inputs, under both aliasing models.
- It did not try other interleavings of panics, other element types (a type whose
  destructor panics), or capacities near the limits, and allocation failure was not
  exercised. Add tests for those.
- Compared with `Vec`, the type lacks `try_reserve`, an allocator parameter, `insert`,
  `remove`, `drain`, `IntoIterator` by value, and the `Clone`, `Debug` and comparison
  impls. Each of those is another set of obligations.

## 2. An intrusive list with pinned nodes

Intrusive means the links live inside the elements, so linking allocates nothing: a good
fit for a wait list where each waiter lives in its own stack frame. The hard part is
lifetime: a node lives in someone else's stack frame or box, and may be dropped while
linked. The design:

- Nodes and the list are `!Unpin` (`PhantomPinned`) and are linked only through
  `Pin<&...>`. Pinning means a linked node does not move, and the drop guarantee means its
  memory is not reused before its destructor runs.
- A node's destructor unlinks it; the list's destructor detaches every node. So no pointer
  survives the thing it points to, in either drop order.
- All mutation goes through `Cell`s reached by shared references, so no `&mut` to a node
  is ever created while others point at it, and the user's own `Pin<&Node>` is never
  invalidated.
- The API never runs user code while it holds a reference derived from a raw pointer:
  values are copied out only for `T: Copy`, and `to_vec` allocates before walking. A
  version that called a user closure per element would be unsound: the closure could drop
  the node being visited.

```rust
use std::cell::Cell;
use std::marker::PhantomPinned;
use std::panic;
use std::pin::{Pin, pin};
use std::ptr::NonNull;

type Link<T> = Cell<Option<NonNull<Node<T>>>>;

/// An element that links itself into a `List` without allocating: the links live in
/// the node. A linked node must not move, so `Node` is `!Unpin` and is linked only
/// while pinned. Pinning also guarantees that its memory is not reused before its
/// destructor runs, and the destructor unlinks it.
pub struct Node<T> {
    value: T,
    prev: Link<T>,
    next: Link<T>,
    // `Some(list)` exactly while the node is linked into that list.
    list: Cell<Option<NonNull<List<T>>>>,
    _pinned: PhantomPinned,
}

/// A doubly linked list of nodes owned by someone else (stack frames, boxes).
///
/// Invariant: every node reachable from `head` is alive, pinned, has `list` pointing
/// here, and has consistent `prev`/`next` links; `len` counts them. All mutation goes
/// through `Cell`s, so shared references to nodes and to the list are never invalidated.
/// The types are neither `Send` nor `Sync` (`Cell`, `NonNull`): single-threaded only.
pub struct List<T> {
    head: Link<T>,
    tail: Link<T>,
    len: Cell<usize>,
    _pinned: PhantomPinned,
}

impl<T> Node<T> {
    #[must_use]
    pub const fn new(value: T) -> Self {
        Self {
            value,
            prev: Cell::new(None),
            next: Cell::new(None),
            list: Cell::new(None),
            _pinned: PhantomPinned,
        }
    }

    #[must_use]
    pub fn value(&self) -> &T {
        &self.value
    }
}

impl<T> List<T> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            head: Cell::new(None),
            tail: Cell::new(None),
            len: Cell::new(0),
            _pinned: PhantomPinned,
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.len.get()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len.get() == 0
    }

    /// Links `node` at the back. Returns `false`, and changes nothing, if the node is
    /// already linked into a list.
    pub fn push_back(self: Pin<&Self>, node: Pin<&Node<T>>) -> bool {
        if node.list.get().is_some() {
            return false;
        }
        let node_ptr = NonNull::from(node.get_ref());
        node.prev.set(self.tail.get());
        node.next.set(None);
        node.list.set(Some(NonNull::from(self.get_ref())));
        match self.tail.get() {
            // SAFETY: `tail` is a linked node of this list, so it is alive (invariant);
            // only a `Cell` is written, through a shared reference.
            Some(tail) => unsafe { tail.as_ref() }.next.set(Some(node_ptr)),
            None => self.head.set(Some(node_ptr)),
        }
        self.tail.set(Some(node_ptr));
        self.len.set(self.len.get() + 1);
        true
    }

    /// Unlinks the first node and returns a copy of its value.
    ///
    /// `T: Copy` is deliberate: copying runs no user code, so no node can be dropped
    /// while this function holds a reference derived from a raw pointer.
    pub fn pop_front(self: Pin<&Self>) -> Option<T>
    where
        T: Copy,
    {
        let first = self.head.get()?;
        // SAFETY: `head` is a linked node of this list, so it is alive (invariant).
        let node = unsafe { first.as_ref() };
        let value = node.value;
        // SAFETY: `node` is linked into `self`.
        unsafe { self.unlink(node) };
        Some(value)
    }

    /// Copies the values out, front to back.
    #[must_use]
    pub fn to_vec(self: Pin<&Self>) -> Vec<T>
    where
        T: Copy,
    {
        // Allocate before walking: `push` then never reallocates, so no code outside this
        // function (not even an allocator) runs while the walk holds node references.
        let mut out = Vec::with_capacity(self.len());
        let mut cursor = self.head.get();
        while let Some(node) = cursor {
            // SAFETY: a node reachable from `head` is alive (invariant), and nothing in
            // this loop can unlink or drop one.
            let node = unsafe { node.as_ref() };
            out.push(node.value);
            cursor = node.next.get();
        }
        out
    }

    /// # Safety
    ///
    /// `node` is linked into `self`.
    unsafe fn unlink(&self, node: &Node<T>) {
        let (prev, next) = (node.prev.take(), node.next.take());
        match prev {
            // SAFETY: the neighbours of a linked node are linked nodes of the same list.
            Some(prev) => unsafe { prev.as_ref() }.next.set(next),
            None => self.head.set(next),
        }
        match next {
            // SAFETY: as above.
            Some(next) => unsafe { next.as_ref() }.prev.set(prev),
            None => self.tail.set(prev),
        }
        node.list.set(None);
        self.len.set(self.len.get() - 1);
    }
}

impl<T> Default for List<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Drop for Node<T> {
    fn drop(&mut self) {
        if let Some(list) = self.list.get() {
            // SAFETY: while a node is linked its list is alive: `List::drop` unlinks every
            // node first, and the list is pinned, so the pointer still addresses it. The
            // node is linked into that list.
            unsafe { list.as_ref().unlink(self) };
        }
    }
}

impl<T> Drop for List<T> {
    fn drop(&mut self) {
        // Detach every node so that none points here after the list is gone.
        let mut cursor = self.head.take();
        while let Some(node) = cursor {
            // SAFETY: a linked node is alive (invariant).
            let node = unsafe { node.as_ref() };
            cursor = node.next.take();
            node.prev.set(None);
            node.list.set(None);
        }
        self.tail.set(None);
        self.len.set(0);
    }
}

fn main() {
    // Nodes declared after the list are dropped first: each unlinks itself.
    let list = pin!(List::new());
    let a = pin!(Node::new(1_u32));
    let b = pin!(Node::new(2_u32));
    let c = pin!(Node::new(3_u32));
    for node in [a.as_ref(), b.as_ref(), c.as_ref()] {
        assert!(list.as_ref().push_back(node));
    }
    assert!(
        !list.as_ref().push_back(b.as_ref()),
        "a linked node is refused"
    );
    {
        let d = pin!(Node::new(4_u32));
        assert!(list.as_ref().push_back(d.as_ref()));
        assert_eq!(list.as_ref().to_vec(), [1, 2, 3, 4]);
    } // `d` unlinks itself here.
    assert_eq!(list.as_ref().to_vec(), [1, 2, 3]);
    assert_eq!(list.as_ref().pop_front(), Some(1));
    assert_eq!(*b.as_ref().value(), 2);

    // A panic while nodes are linked: unwinding drops them, and they unlink themselves.
    let result = panic::catch_unwind(panic::AssertUnwindSafe(|| {
        let e = pin!(Node::new(5_u32));
        assert!(list.as_ref().push_back(e.as_ref()));
        panic!("failure while linked");
    }));
    assert!(result.is_err());
    assert_eq!(list.as_ref().to_vec(), [2, 3]);

    // Nodes declared before the list outlive it: the list detaches them when dropped.
    let early = pin!(Node::new(9_u32));
    {
        let short_list = pin!(List::new());
        assert!(short_list.as_ref().push_back(early.as_ref()));
        assert_eq!(short_list.len(), 1);
    }
    assert!(
        list.as_ref().push_back(early.as_ref()),
        "detached, so it can be linked again"
    );
    assert_eq!(list.as_ref().to_vec(), [2, 3, 9]);
    assert!(!list.is_empty());
}
```

What makes each `unsafe` block sound, in one sentence: every pointer the list holds
points to a node that is linked, a linked node is alive because its destructor would have
unlinked it, and its memory cannot have been reused because it is pinned.

What would break it, and so must stay out of the API:

- A method that hands out `&T` to a linked node for longer than one call (the owner could
  drop the node while the reference lives), or calls user code during a walk.
- `Send` or `Sync`: the `Cell` links are not synchronised. A thread-safe version needs a
  lock around every link update and a new proof.
- Linking an unpinned node: prevented because `Node` is `!Unpin`, so safe code can only
  obtain `Pin<&Node>` through `pin!` or `Box::pin`.

The tests cover both drop orders, unlinking during a panic, refusing a node that is already
linked, and relinking a node after its list is gone. Before using such a type, add a test
per method under Miri with both models, and loom tests if it ever becomes concurrent
(`.claude/skills/rust-lock-free-concurrency/references/verification.md`).

## 3. Sources

- `std::alloc::{alloc, realloc, dealloc, handle_alloc_error, Layout}` and the `GlobalAlloc`
  safety sections; `std::ptr` (`copy`, `copy_nonoverlapping`, `drop_in_place`,
  `slice_from_raw_parts_mut`); `NonNull::dangling`; `slice::from_raw_parts`.
- `std::pin` (`pin!`, the drop guarantee, `PhantomPinned`); `std::cell::Cell`.
- Rustonomicon: Implementing `Vec` (layout, allocating, handling zero-sized types,
  deallocating); `PhantomData`; Exception Safety.
