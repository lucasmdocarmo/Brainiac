# Queues: SPSC, MPSC, MPMC and the Disruptor pattern

Three complete queues with their proofs and model tests, and the Disruptor pattern in outline.
They are here to be read, reviewed against and adapted. For production use, first look at the
published crates in `references/crates.md`: `rtrb` for SPSC, `crossbeam-queue::ArrayQueue`
for bounded MPMC.

Every program below was built and run on the Rust Playground (stable 1.100.0, and again on
1.100.1 on 2026-12-07), is clean under Clippy 0.1.100, unchanged by rustfmt, and ran under
Miri with Stacked Borrows and with Tree Borrows without a report (where the Playground's time
limit required it, with the loop counts reduced to a tenth). Each has a loom model. **No model
was run under loom**: loom is not available on the Playground and no toolchain was at hand.
`references/verification.md` says what was done instead and how to run the models.

## Vocabulary

- **Wait-free**: every call finishes in a bounded number of its own steps.
- **Lock-free**: some thread always completes its call in a bounded number of steps; an
  individual thread can retry for ever.
- **Blocking without a mutex ("lockless")**: no lock is taken, but one thread that stops at
  the wrong instruction stops the others. Two of the three queues below are in this class at one
  point, and their author says so. It matters when a thread can be descheduled: with fewer
  cores than runnable threads, without pinning, or in a virtual machine.
- **Linearizable**: every call appears to take effect at one instant between its start and
  its return. A queue that can answer "empty" while a completed push is inside it is not.

A property claimed for an algorithm holds only if the allocator, the reclamation scheme and
the wait strategy it is combined with have it too.

## Which queue

| Producers and consumers | Bounded | Use | Progress | Allocation per message |
|---|---|---|---|---|
| 1 and 1 | Yes | The SPSC ring below, or `rtrb` | Wait-free | None |
| Many and 1 | No | The Vyukov node queue below | Push: two atomic steps, no loop. Pop: stalls while a push is half done | One node per push |
| Many and 1 | Yes | One SPSC ring per producer, polled in turn; or the bounded MPMC queue | As the parts | None |
| Many and many | Yes | The sequence-number queue below, or `ArrayQueue` | Not lock-free in the strict sense | None |
| 1 (or many) to several consumers that each see every message | Yes | Disruptor pattern | Depends on the wait strategy | None |

A hot path takes a bounded queue, sized from a measured maximum, and treats "full" as an
event with a decided answer: drop, overwrite the oldest, or push back on the source. An
unbounded queue turns overload into memory growth and queueing delay.

"One SPSC ring per producer" is usually the best many-to-one design for pinned threads: each
ring has one writer and one reader per index, so no cache line is written by two producers.
The price is that the consumer chooses the polling order, so there is no global order between
producers.

## Bounded SPSC ring with split handles and cached indices

Design points, each visible in the code:

- **Split handles.** `Producer` and `Consumer` are separate, not `Clone`, and their methods
  take `&mut self`. The compiler therefore enforces "one producer, one consumer", which is
  what the `unsafe impl Sync` relies on.
- **Free-running counters.** `head` and `tail` count pushes and pops and wrap with the machine
  word. The slot is `counter & mask`. Full is `tail - head == capacity`, so all slots are used
  and no slot is wasted to tell full from empty.
- **Cached indices.** Each side keeps its own copy of the other side's counter and reloads it
  only when the copy says "full" or "empty". In the steady state a push touches the
  consumer's cache line only once per lap of free space, not once per message.
- **Local copy of the own counter.** The producer never loads `tail`: it is the only writer.
- **Padding.** `head` and `tail` are on separate cache lines (`references/false-sharing.md`).
- **Orderings.** One Release store and at most one Acquire load per call; nothing stronger.
  On x86-64 all of these are plain `mov` instructions.

```rust
//! Bounded single-producer single-consumer ring. Rust 1.100, edition 2024, no dependencies.

use std::mem::MaybeUninit;

/// Everything the protocol touches comes from here, so that a loom build can swap the
/// module (`references/verification.md`). In a crate this module is `#[cfg(not(loom))]`.
mod sync {
    pub(crate) use std::sync::Arc;
    pub(crate) use std::sync::atomic::{AtomicUsize, Ordering};

    /// `std::cell::UnsafeCell` behind the closure API that loom's cell has.
    pub(crate) struct UnsafeCell<T>(std::cell::UnsafeCell<T>);

    impl<T> UnsafeCell<T> {
        pub(crate) fn new(value: T) -> Self {
            Self(std::cell::UnsafeCell::new(value))
        }

        pub(crate) fn with_mut<R>(&self, f: impl FnOnce(*mut T) -> R) -> R {
            f(self.0.get())
        }
    }
}

use sync::{Arc, AtomicUsize, Ordering, UnsafeCell};

/// Gives the wrapped value cache lines of its own. 128 bytes is the alignment
/// `crossbeam_utils::CachePadded` uses on x86-64 and AArch64.
#[repr(align(128))]
struct Padded<T>(T);

struct Ring<T> {
    /// Count of values popped so far. Stored only by the consumer.
    head: Padded<AtomicUsize>,
    /// Count of values pushed so far. Stored only by the producer.
    tail: Padded<AtomicUsize>,
    /// Capacity minus one; the capacity is a power of two.
    mask: usize,
    slots: Box<[UnsafeCell<MaybeUninit<T>>]>,
}

// SAFETY: the only shared access to a `Ring` is through one `Producer` and one `Consumer`.
// Their methods take `&mut self`, so at most one thread writes slots and stores `tail`, and
// at most one thread reads slots and stores `head`. A slot is written only while it is
// outside `head..tail` and read only while it is inside; the Release stores and Acquire
// loads of the two counters order each write of a slot before its read and each read
// before the next write. `T: Send` because values cross from one thread to the other.
unsafe impl<T: Send> Sync for Ring<T> {}

/// The sending half. Not `Clone`: there is exactly one.
pub struct Producer<T> {
    ring: Arc<Ring<T>>,
    /// The producer's own copy of `ring.tail`; it never has to load what only it stores.
    tail: usize,
    /// The last value of `ring.head` this side saw. Possibly stale, never ahead.
    cached_head: usize,
}

/// The receiving half. Not `Clone`: there is exactly one.
pub struct Consumer<T> {
    ring: Arc<Ring<T>>,
    head: usize,
    cached_tail: usize,
}

/// Creates a ring for `capacity` values, or `None` unless `capacity` is a power of two.
/// This is the only allocation; `push` and `pop` never allocate.
#[must_use]
pub fn spsc<T>(capacity: usize) -> Option<(Producer<T>, Consumer<T>)> {
    if !capacity.is_power_of_two() {
        return None;
    }
    let slots = (0..capacity)
        .map(|_| UnsafeCell::new(MaybeUninit::uninit()))
        .collect();
    let ring = Arc::new(Ring {
        head: Padded(AtomicUsize::new(0)),
        tail: Padded(AtomicUsize::new(0)),
        mask: capacity - 1,
        slots,
    });
    let producer = Producer {
        ring: Arc::clone(&ring),
        tail: 0,
        cached_head: 0,
    };
    Some((
        producer,
        Consumer {
            ring,
            head: 0,
            cached_tail: 0,
        },
    ))
}

impl<T> Producer<T> {
    /// Appends `value`, or hands it back when the ring is full. Never blocks, never loops.
    pub fn push(&mut self, value: T) -> Result<(), T> {
        let ring = &*self.ring;
        let capacity = ring.mask + 1;
        if self.tail.wrapping_sub(self.cached_head) == capacity {
            // Full according to the cached copy: only now touch the consumer's cache line.
            // Acquire pairs with the Release store of `head` in `pop`.
            self.cached_head = ring.head.0.load(Ordering::Acquire);
            if self.tail.wrapping_sub(self.cached_head) == capacity {
                return Err(value);
            }
        }
        // SAFETY: the slot is outside `head..tail`, so it holds no value, and the consumer
        // does not touch it before it observes the Release store of `tail` below. This is
        // the only producer, so nothing else writes the slot.
        ring.slots[self.tail & ring.mask]
            .with_mut(|slot| unsafe { slot.write(MaybeUninit::new(value)) });
        self.tail = self.tail.wrapping_add(1);
        // Release publishes the slot: the write above happens before any `pop` whose
        // Acquire load sees this value.
        ring.tail.0.store(self.tail, Ordering::Release);
        Ok(())
    }

    /// True when the consumer has been dropped: nothing will read what is pushed.
    #[must_use]
    pub fn is_abandoned(&self) -> bool {
        Arc::strong_count(&self.ring) < 2
    }
}

impl<T> Consumer<T> {
    /// Removes the oldest value, or returns `None` when the ring is empty.
    pub fn pop(&mut self) -> Option<T> {
        let ring = &*self.ring;
        if self.head == self.cached_tail {
            // Empty according to the cached copy: refresh it.
            // Acquire pairs with the Release store of `tail` in `push`.
            self.cached_tail = ring.tail.0.load(Ordering::Acquire);
            if self.head == self.cached_tail {
                return None;
            }
        }
        // SAFETY: `head != tail`, so the producer wrote this slot before the Release store
        // that the Acquire load observed, and it does not write the slot again until it
        // observes the Release store of `head` below. This is the only consumer, so the
        // value is read exactly once.
        let value =
            ring.slots[self.head & ring.mask].with_mut(|slot| unsafe { slot.read().assume_init() });
        self.head = self.head.wrapping_add(1);
        ring.head.0.store(self.head, Ordering::Release);
        Some(value)
    }

    /// True when the producer has been dropped. Values already pushed can still be popped.
    #[must_use]
    pub fn is_abandoned(&self) -> bool {
        Arc::strong_count(&self.ring) < 2
    }
}

impl<T> Drop for Ring<T> {
    fn drop(&mut self) {
        // `&mut self`: both handles are gone and their last stores are visible here.
        let tail = self.tail.0.load(Ordering::Relaxed);
        let mut head = self.head.0.load(Ordering::Relaxed);
        while head != tail {
            // SAFETY: slots in `head..tail` hold values that were pushed and not popped,
            // and nothing else can reach the ring any more.
            self.slots[head & self.mask].with_mut(|slot| unsafe { (*slot).assume_init_drop() });
            head = head.wrapping_add(1);
        }
    }
}

fn main() {
    const MESSAGES: u64 = 2_000;
    assert!(spsc::<u8>(6).is_none());
    let Some((mut tx, mut rx)) = spsc::<String>(8) else {
        return;
    };

    let producer = std::thread::spawn(move || {
        for n in 0..MESSAGES {
            let mut message = n.to_string();
            // Busy-wait back-pressure: the hand-off loop of a pinned thread.
            while let Err(back) = tx.push(message) {
                message = back;
                std::hint::spin_loop();
            }
        }
        // Left in the ring on purpose: `Ring::drop` must free it.
        let _ = tx.push(String::from("never popped"));
    });

    let mut next = 0;
    while next < MESSAGES {
        match rx.pop() {
            Some(message) => {
                assert_eq!(message, next.to_string());
                next += 1;
            }
            None => std::hint::spin_loop(),
        }
    }
    producer.join().expect("the producer does not panic");
    assert!(rx.is_abandoned());
}
```

What it costs and what it does not do:

- The slot index is bounds-checked (`ring.slots[...]`). The mask makes the check always pass,
  but the compiler cannot see that the mask belongs to the slice. Removing it with
  `get_unchecked` is an `unsafe` optimisation that needs a benchmark showing the difference
  (`.claude/rules/rust/performance.md`).
- It does not block. A consumer with nothing to do spins, or parks itself with a flag and
  `thread::park` (`references/locks.md`). Spinning is right only for a thread with a core to
  itself.
- One value per call. For bulk transfer, `rtrb` has chunk operations (`write_chunk`,
  `read_chunk`) that handle many slots per call.
- `is_abandoned` is a hint, as in `rtrb`: the other side may be dropped right after it
  returns `false`.

```rust
// loom model for the ring above. Run: RUSTFLAGS="--cfg loom" cargo test --release
#[cfg(loom)]
#[test]
fn spsc_keeps_order_and_loses_nothing() {
    loom::model(|| {
        // Capacity 2 and three pushes: the ring is full, empty and wrapped in some runs.
        let (mut tx, mut rx) = spsc::<u32>(2).expect("2 is a power of two");
        let producer = loom::thread::spawn(move || {
            let mut accepted = 0;
            for value in 1..=3 {
                if tx.push(value).is_ok() {
                    accepted += 1;
                } else {
                    break;
                }
            }
            accepted
        });

        let mut got = Vec::new();
        got.extend(rx.pop());
        got.extend(rx.pop());
        let accepted = producer.join().expect("the producer does not panic");
        while let Some(value) = rx.pop() {
            got.push(value);
        }

        // Whatever was accepted arrives once, in order: 1, then 2, then 3.
        assert!(accepted >= 2, "two pushes always fit in a ring of two");
        let expected: Vec<u32> = (1..=accepted).collect();
        assert_eq!(got, expected);
        assert!(rx.is_abandoned());
    });
}
```

## MPSC: the Vyukov node queue

The algorithm is Dmitry Vyukov's "non-intrusive MPSC node-based queue" (published on his
site, now at `https://sites.google.com/site/1024cores/home/lock-free-algorithms/queues/non-intrusive-mpsc-node-based-queue`;
the old address `www.1024cores.net` now shows an unrelated site). The Rust code below was
written for this skill.

How it works: the queue is a singly linked list with a permanent dummy node (the stub). A
producer swaps the shared `head` pointer to its new node and then links the previous head to
it. The consumer owns the `tail` end and follows `next` pointers.

Properties, as the author states them and as the code shows:

- **A push is one swap and one store, with no loop**: producers never retry.
- **No ABA problem and no reclamation scheme.** A producer only swaps; it never compares a
  pointer. Only the consumer frees nodes, and only nodes that no producer can still reach.
- **The pop is not lock-free.** Between a producer's swap and its store the list is cut. Until
  that producer runs again the consumer cannot reach that node or any node pushed after it.
  The window is two instructions wide, and a thread descheduled inside it stalls the consumer
  for a scheduling quantum. `try_recv` reports this state as `Linking` instead of hiding it
  behind `Empty`.
- **It is not linearizable**, for the same reason: a push that has returned can be invisible
  behind one that has not.
- **Messages from one producer stay in order.** There is no order between producers beyond
  the order of their swaps.
- **Every push allocates a node and every pop frees one**, on different threads. That is a
  cross-thread free for the allocator on every message. On a hot path, take the nodes from a
  pool, use the intrusive variant of the algorithm (the node is part of the message), or use
  bounded rings.

```rust
//! Unbounded multi-producer single-consumer queue. The algorithm is Dmitry Vyukov's
//! "non-intrusive MPSC node-based queue"; this Rust code was written for this page.
//! Rust 1.100, edition 2024, no dependencies.

use std::marker::PhantomData;
use std::ptr;

/// In a crate this module is `#[cfg(not(loom))]` and has a loom twin
/// (`references/verification.md`).
mod sync {
    pub(crate) use std::hint::spin_loop;
    pub(crate) use std::sync::Arc;
    pub(crate) use std::sync::atomic::{AtomicPtr, Ordering};

    pub(crate) struct UnsafeCell<T>(std::cell::UnsafeCell<T>);

    impl<T> UnsafeCell<T> {
        pub(crate) fn new(value: T) -> Self {
            Self(std::cell::UnsafeCell::new(value))
        }

        pub(crate) fn with_mut<R>(&self, f: impl FnOnce(*mut T) -> R) -> R {
            f(self.0.get())
        }
    }
}

use sync::{Arc, AtomicPtr, Ordering, UnsafeCell, spin_loop};

struct Node<T> {
    next: AtomicPtr<Node<T>>,
    /// `None` in the stub node, `Some` in every node that carries a message.
    value: Option<T>,
}

impl<T> Node<T> {
    fn alloc(value: Option<T>) -> *mut Self {
        Box::into_raw(Box::new(Self {
            next: AtomicPtr::new(ptr::null_mut()),
            value,
        }))
    }
}

struct Shared<T> {
    /// The node pushed last. Every producer swaps it.
    head: AtomicPtr<Node<T>>,
    /// The stub: the node whose value was already taken. Only the receiver uses it.
    tail: UnsafeCell<*mut Node<T>>,
    /// `AtomicPtr<U>` is `Send + Sync` for every `U`, so without this field `Shared<Rc<_>>`
    /// would be shareable. The raw pointer switches both auto traits off; the two impls
    /// below state the real conditions.
    _owns: PhantomData<*mut Node<T>>,
}

// SAFETY: a `Shared` owns its nodes and the `T`s in them, and it may be dropped on any
// thread, so moving it needs `T: Send`.
unsafe impl<T: Send> Send for Shared<T> {}
// SAFETY: threads that share a `Shared` exchange `T`s by value and never share a `&T`, so
// `T: Send` is enough. `head` is atomic. `tail` is touched only through the unique
// `Receiver` (`&mut self`) and in `drop`. A node is written by its producer before the
// Release store that links it, and read by the receiver after the Acquire load that
// finds it. The one other writer of a node is the next producer, which stores its `next`
// only after its `AcqRel` swap took the node from this producer's `AcqRel` swap, so the
// node's creation happens before that store.
unsafe impl<T: Send> Sync for Shared<T> {}

/// A sending handle. Clone it for each producer.
pub struct Sender<T>(Arc<Shared<T>>);

/// The receiving handle. Not `Clone`: there is exactly one consumer.
pub struct Receiver<T>(Arc<Shared<T>>);

/// What `Receiver::try_recv` found.
#[derive(Debug, PartialEq, Eq)]
pub enum TryRecv<T> {
    /// The oldest message.
    Message(T),
    /// No message has been sent that was not received.
    Empty,
    /// A producer has swapped `head` and not yet linked its node. Messages exist
    /// but cannot be reached until that producer runs again.
    Linking,
}

/// Creates the queue. This allocates the stub node.
#[must_use]
pub fn mpsc<T>() -> (Sender<T>, Receiver<T>) {
    let stub = Node::alloc(None);
    let shared = Arc::new(Shared {
        head: AtomicPtr::new(stub),
        tail: UnsafeCell::new(stub),
        _owns: PhantomData,
    });
    (Sender(Arc::clone(&shared)), Receiver(shared))
}

impl<T> Clone for Sender<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> Sender<T> {
    /// Appends `value`. One allocation, one atomic swap and one atomic store: no loop.
    pub fn send(&self, value: T) {
        let node = Node::alloc(Some(value));
        // AcqRel: Release publishes the new node's contents to the producer that swaps
        // next; Acquire makes the contents of `prev`, published the same way, visible here.
        let prev = self.0.head.swap(node, Ordering::AcqRel);
        // A producer that stops here leaves the list cut in two until it resumes.
        // SAFETY: `prev` came out of `head`, so it is a node of this queue. The receiver
        // frees a node only after it has seen that node's `next` non-null, and `next` of
        // `prev` is null until the store below, which only this call performs.
        unsafe { (*prev).next.store(node, Ordering::Release) };
    }
}

impl<T> Receiver<T> {
    /// Takes the oldest message if one is reachable. Never blocks.
    pub fn try_recv(&mut self) -> TryRecv<T> {
        let shared = &*self.0;
        shared.tail.with_mut(|tail| {
            // SAFETY: `tail` is used only here and in `drop`. `&mut self` on the unique
            // `Receiver` excludes a second call, and `drop` needs every handle gone.
            let stub = unsafe { *tail };
            // SAFETY: the stub is owned by the queue and freed only below or in `drop`.
            // Acquire pairs with the Release store in `send`.
            let next = unsafe { (*stub).next.load(Ordering::Acquire) };
            if next.is_null() {
                return if shared.head.load(Ordering::Acquire) == stub {
                    TryRecv::Empty
                } else {
                    TryRecv::Linking
                };
            }
            // SAFETY: `next` was linked by the Release store in `send`, after its producer
            // initialised it, and only the receiver frees nodes. Producers touch only the
            // `next` field of a node, so this exclusive borrow of `value` overlaps nothing.
            let value = unsafe { (*next).value.take() };
            // SAFETY: `next` is the new stub. The old stub is unreachable: `head` moved
            // past it before its `next` became non-null, and the one producer that held
            // it finished with it by performing that store. It came from `Box::into_raw`.
            unsafe {
                *tail = next;
                drop(Box::from_raw(stub));
            }
            match value {
                Some(message) => TryRecv::Message(message),
                // Not reachable: only the stub holds `None`, and `next` was a message node.
                None => TryRecv::Empty,
            }
        })
    }

    /// Waits for a message by spinning. Use only where a core is reserved for it.
    pub fn recv_spin(&mut self) -> T {
        loop {
            match self.try_recv() {
                TryRecv::Message(message) => return message,
                TryRecv::Empty | TryRecv::Linking => spin_loop(),
            }
        }
    }
}

impl<T> Drop for Shared<T> {
    fn drop(&mut self) {
        self.tail.with_mut(|tail| {
            // SAFETY: `&mut self`: no handle is left, so nothing else reads `tail`.
            let mut node = unsafe { *tail };
            while !node.is_null() {
                // SAFETY: every node from the stub onwards is owned by the queue, came from
                // `Box::into_raw`, and is freed exactly once here. Every `send` has
                // returned, so every node is linked and the chain ends in null.
                let boxed = unsafe { Box::from_raw(node) };
                node = boxed.next.load(Ordering::Relaxed);
            }
        });
    }
}

fn main() {
    const PRODUCERS: usize = 3;
    const PER_PRODUCER: usize = 1_000;
    let (tx, mut rx) = mpsc::<(usize, usize)>();
    assert_eq!(rx.try_recv(), TryRecv::Empty);

    let producers: Vec<_> = (0..PRODUCERS)
        .map(|id| {
            let tx = tx.clone();
            std::thread::spawn(move || {
                for n in 0..PER_PRODUCER {
                    tx.send((id, n));
                }
            })
        })
        .collect();

    // Each producer's messages arrive in the order that producer sent them.
    let mut expected = [0_usize; PRODUCERS];
    let mut received = 0;
    while received < PRODUCERS * PER_PRODUCER {
        let (id, n) = rx.recv_spin();
        assert_eq!(n, expected[id]);
        expected[id] += 1;
        received += 1;
    }
    for producer in producers {
        producer.join().expect("a producer does not panic");
    }
    assert_eq!(rx.try_recv(), TryRecv::Empty);

    // Messages left in the queue are freed by `Shared::drop`.
    tx.send((0, 0));
    tx.send((0, 1));
}
```

Three details that reviews should check in any implementation of this queue:

- The swap is `AcqRel`, and neither half may be dropped. The new node's `next` is written
  without an atomic operation when the node is created (`AtomicPtr::new` inside `Box::new`);
  the next producer writes the same field with its atomic store. Only the Release half of
  this producer's swap, read by the Acquire half of the next producer's swap, orders the two
  writes; without that edge they race, which is undefined behaviour. Measured on 2026-12-07:
  the program above with the swap changed to `Relaxed`, to `Release` or to `Acquire` is
  stopped by Miri, under both aliasing models, with "Undefined Behavior: Data race detected"
  between the write that created the node and the atomic store to `(*prev).next`. On x86-64
  a swap is the same `xchg` at every ordering, so no test on that hardware shows the
  difference.
- `Shared<T>` contains only an `AtomicPtr` and a cell of a raw pointer. Without the marker
  field and the explicit impls, the compiler's automatic `Send` and `Sync` would have no bound
  on `T` (`references/memory-model-and-atomics.md`).
- The consumer frees the old stub while the producer that linked it may still, formally, hold
  a `&AtomicPtr` into it (the `&self` of `store`). That is permitted because every byte the
  reference covers is inside an `UnsafeCell` (Rust 1.64 release notes: it is valid to
  deallocate memory pointed to by such a `&T`).

```rust
// loom model for the queue above. Run: RUSTFLAGS="--cfg loom" cargo test --release
#[cfg(loom)]
#[test]
fn mpsc_delivers_everything_in_per_producer_order() {
    loom::model(|| {
        let (tx, mut rx) = mpsc::<(u8, u8)>();
        let producers: Vec<_> = (0..2_u8)
            .map(|id| {
                let tx = tx.clone();
                loom::thread::spawn(move || {
                    tx.send((id, 0));
                    tx.send((id, 1));
                })
            })
            .collect();

        // Receive while the producers run: any of the three answers is legal here.
        let mut got = Vec::new();
        for _ in 0..2 {
            match rx.try_recv() {
                TryRecv::Message(message) => got.push(message),
                TryRecv::Empty | TryRecv::Linking => {}
            }
        }
        for producer in producers {
            producer.join().expect("a producer does not panic");
        }
        // Every `send` has returned, so nothing can be `Linking` any more.
        loop {
            match rx.try_recv() {
                TryRecv::Message(message) => got.push(message),
                TryRecv::Empty => break,
                TryRecv::Linking => panic!("no producer is inside `send`"),
            }
        }

        assert_eq!(got.len(), 4);
        for id in 0..2_u8 {
            let from_one: Vec<u8> = got.iter().filter(|m| m.0 == id).map(|m| m.1).collect();
            assert_eq!(from_one, [0, 1]);
        }
    });
}
```

## Bounded MPMC: one sequence number per cell

The algorithm is Dmitry Vyukov's "bounded MPMC queue" (`https://sites.google.com/site/1024cores/home/lock-free-algorithms/queues/bounded-mpmc-queue`).
The source of `crossbeam-queue::ArrayQueue` (0.3.14) says it is based on the same algorithm. The Rust code below was
written for this skill.

How it works: each cell carries a sequence number that says which position may use it next.
A push at position `p` needs the cell to say `p`; it claims `p` by compare-exchange on the
enqueue counter, writes the value, and sets the cell to `p + 1`. A pop at `p` needs `p + 1`;
it claims `p` on the dequeue counter, reads, and sets the cell to `p + capacity`.

Properties:

- **One compare-exchange per operation and no allocation**, as the author describes it.
- **Producers and consumers touch different counters**; while the queue is neither full nor
  empty they share only the cell.
- **The counters are loaded and exchanged with `Relaxed`.** A position only selects a cell.
  All ordering of the cell's contents comes from the cell's own sequence: Release on store,
  Acquire on load.
- **Not lock-free in the strict sense**; the author says so. A thread that has claimed a
  position and not yet stored the sequence blocks the cell, and with it every operation that
  reaches that cell.
- **"Full" and "empty" mean "the next cell is not ready".** `pop` can return `None` while a
  later push has completed, because an earlier push still owns the next cell. Code that
  treats `None` as "the queue is empty" (for example a shutdown check) must account for that.
- **Fairness is not provided.** Under contention a thread can lose the compare-exchange any
  number of times.

```rust
//! Bounded multi-producer multi-consumer queue. The algorithm is Dmitry Vyukov's "bounded
//! MPMC queue" (one sequence number per cell); this Rust code was written for this page.
//! Rust 1.100, edition 2024, no dependencies.

use std::mem::MaybeUninit;

/// In a crate this module is `#[cfg(not(loom))]` and has a loom twin
/// (`references/verification.md`).
mod sync {
    pub(crate) use std::sync::atomic::{AtomicUsize, Ordering};

    pub(crate) struct UnsafeCell<T>(std::cell::UnsafeCell<T>);

    impl<T> UnsafeCell<T> {
        pub(crate) fn new(value: T) -> Self {
            Self(std::cell::UnsafeCell::new(value))
        }

        pub(crate) fn with_mut<R>(&self, f: impl FnOnce(*mut T) -> R) -> R {
            f(self.0.get())
        }
    }
}

use sync::{AtomicUsize, Ordering, UnsafeCell};

#[repr(align(128))]
struct Padded<T>(T);

struct Cell<T> {
    /// Says whose turn the cell is. For the cell at index `i` of a queue of capacity `C`:
    /// `i + k * C` means "free for the push at position `i + k * C`";
    /// `i + k * C + 1` means "holds the value for the pop at position `i + k * C`".
    sequence: AtomicUsize,
    value: UnsafeCell<MaybeUninit<T>>,
}

/// A fixed-capacity queue that any number of threads may push to and pop from.
pub struct Mpmc<T> {
    /// Position of the next push.
    enqueue_pos: Padded<AtomicUsize>,
    /// Position of the next pop.
    dequeue_pos: Padded<AtomicUsize>,
    mask: usize,
    cells: Box<[Cell<T>]>,
}

// SAFETY: winning the compare-exchange on `enqueue_pos` (or `dequeue_pos`) for position `p`
// gives one thread the exclusive right to write (or read) the cell of `p`, because the
// counters only grow and a cell's sequence admits one position at a time. The Release
// store of `sequence` after each access and the Acquire load before the next one order the
// accesses to a cell. Values move between threads, so `T: Send`; no `&T` is ever shared.
unsafe impl<T: Send> Sync for Mpmc<T> {}

impl<T> Mpmc<T> {
    /// Creates a queue for `capacity` values, or `None` unless `capacity` is a power of
    /// two. This is the only allocation.
    #[must_use]
    pub fn new(capacity: usize) -> Option<Self> {
        if !capacity.is_power_of_two() {
            return None;
        }
        let cells = (0..capacity)
            .map(|i| Cell {
                sequence: AtomicUsize::new(i),
                value: UnsafeCell::new(MaybeUninit::uninit()),
            })
            .collect();
        Some(Self {
            enqueue_pos: Padded(AtomicUsize::new(0)),
            dequeue_pos: Padded(AtomicUsize::new(0)),
            mask: capacity - 1,
            cells,
        })
    }

    /// Appends `value`, or hands it back when the cell for the next position is not free.
    pub fn push(&self, value: T) -> Result<(), T> {
        // Relaxed: a position only selects a cell. The cell's sequence does the ordering.
        let mut pos = self.enqueue_pos.0.load(Ordering::Relaxed);
        loop {
            let cell = &self.cells[pos & self.mask];
            // Acquire pairs with the Release store in the `pop` that emptied this cell.
            let sequence = cell.sequence.load(Ordering::Acquire);
            let lag = sequence.wrapping_sub(pos).cast_signed();
            if lag == 0 {
                // The cell is free for `pos`. Claim the position; weak, since this is a loop.
                match self.enqueue_pos.0.compare_exchange_weak(
                    pos,
                    pos.wrapping_add(1),
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                ) {
                    Ok(_) => {
                        // SAFETY: this thread won position `pos`, so no other push writes
                        // the cell, and no pop reads it before the store below. The cell
                        // is empty: its last value, if any, was moved out by the pop that
                        // stored the sequence this thread loaded with Acquire.
                        cell.value
                            .with_mut(|slot| unsafe { slot.write(MaybeUninit::new(value)) });
                        cell.sequence.store(pos.wrapping_add(1), Ordering::Release);
                        return Ok(());
                    }
                    Err(current) => pos = current,
                }
            } else if lag < 0 {
                // The cell still holds the value pushed one lap ago: the queue is full,
                // or the pop that owns this cell has not finished.
                return Err(value);
            } else {
                // Another push took `pos` already. Read the counter again.
                pos = self.enqueue_pos.0.load(Ordering::Relaxed);
            }
        }
    }

    /// Removes the oldest value, or returns `None` when the cell for the next position
    /// holds no value yet.
    pub fn pop(&self) -> Option<T> {
        let mut pos = self.dequeue_pos.0.load(Ordering::Relaxed);
        loop {
            let cell = &self.cells[pos & self.mask];
            // Acquire pairs with the Release store in the `push` that filled this cell.
            let sequence = cell.sequence.load(Ordering::Acquire);
            let lag = sequence.wrapping_sub(pos.wrapping_add(1)).cast_signed();
            if lag == 0 {
                match self.dequeue_pos.0.compare_exchange_weak(
                    pos,
                    pos.wrapping_add(1),
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                ) {
                    Ok(_) => {
                        // SAFETY: this thread won position `pos`, so it is the only reader
                        // of the cell, and the push that wrote the value published it with
                        // the Release store this thread loaded with Acquire. No push
                        // writes the cell again before the store below.
                        let value = cell
                            .value
                            .with_mut(|slot| unsafe { slot.read().assume_init() });
                        // Free the cell for the push one lap later.
                        cell.sequence.store(
                            pos.wrapping_add(self.mask).wrapping_add(1),
                            Ordering::Release,
                        );
                        return Some(value);
                    }
                    Err(current) => pos = current,
                }
            } else if lag < 0 {
                // Nothing was pushed at `pos`, or the push that owns it has not finished.
                return None;
            } else {
                pos = self.dequeue_pos.0.load(Ordering::Relaxed);
            }
        }
    }
}

impl<T> Drop for Mpmc<T> {
    fn drop(&mut self) {
        // `&mut self`: no other thread is inside `push` or `pop`, so `pop` sees everything.
        while self.pop().is_some() {}
    }
}

fn main() {
    const PRODUCERS: usize = 2;
    const CONSUMERS: usize = 2;
    const PER_PRODUCER: usize = 1_000;
    assert!(Mpmc::<u8>::new(12).is_none());
    let Some(queue) = Mpmc::<usize>::new(16) else {
        return;
    };
    let received = AtomicUsize::new(0);
    let sum = AtomicUsize::new(0);

    std::thread::scope(|scope| {
        for _ in 0..PRODUCERS {
            scope.spawn(|| {
                for n in 1..=PER_PRODUCER {
                    while queue.push(n).is_err() {
                        std::hint::spin_loop();
                    }
                }
            });
        }
        for _ in 0..CONSUMERS {
            scope.spawn(|| {
                // Relaxed: plain counters; the end of the scope publishes the final values.
                while received.load(Ordering::Relaxed) < PRODUCERS * PER_PRODUCER {
                    match queue.pop() {
                        Some(n) => {
                            sum.fetch_add(n, Ordering::Relaxed);
                            received.fetch_add(1, Ordering::Relaxed);
                        }
                        None => std::hint::spin_loop(),
                    }
                }
            });
        }
    });

    // Every value arrived exactly once.
    assert_eq!(
        sum.into_inner(),
        PRODUCERS * PER_PRODUCER * (PER_PRODUCER + 1) / 2
    );

    // A full queue refuses; values left inside are dropped with the queue.
    let Some(small) = Mpmc::new(2) else { return };
    assert!(small.push(String::from("a")).is_ok());
    assert!(small.push(String::from("b")).is_ok());
    assert_eq!(small.push(String::from("c")), Err(String::from("c")));
    assert_eq!(small.pop().as_deref(), Some("a"));
}
```

```rust
// loom model for the queue above. Run: RUSTFLAGS="--cfg loom" cargo test --release
#[cfg(loom)]
#[test]
fn mpmc_hands_out_each_value_exactly_once() {
    loom::model(|| {
        let queue = loom::sync::Arc::new(Mpmc::<u32>::new(2).expect("2 is a power of two"));
        let workers: Vec<_> = (1..=2_u32)
            .map(|value| {
                let queue = loom::sync::Arc::clone(&queue);
                loom::thread::spawn(move || {
                    // Two pushes in total into two cells: neither can find its cell taken.
                    queue
                        .push(value)
                        .expect("the queue has room for both values");
                    // `None` is legal: the other push may own the first cell and not have
                    // filled it yet, even though this thread's own push has returned.
                    queue.pop()
                })
            })
            .collect();

        let mut got: Vec<u32> = Vec::new();
        for worker in workers {
            got.extend(worker.join().expect("a worker does not panic"));
        }
        while let Some(value) = queue.pop() {
            got.push(value);
        }
        got.sort_unstable();
        assert_eq!(got, [1, 2]);
    });
}
```

When many threads push, the enqueue counter is one cache line that all of them write: the
queue is correct with any number of producers and does not scale with them. If the profile
shows that line as contended (`perf c2c`, `references/false-sharing.md`), shard: one queue
per producer or per core.

## The Disruptor pattern, in outline

The Disruptor (LMAX Exchange, Java; the description here follows its user guide) is a ring
buffer used differently from a queue:

- **Events are preallocated in the ring and reused.** A producer claims the next sequence
  number, writes into the slot in place, then publishes the sequence. Nothing is allocated or
  moved per message.
- **Every consumer sees every event.** Each consumer has its own sequence (its read position).
  A queue hands each message to one consumer; the Disruptor multicasts.
- **Consumers can depend on each other.** A consumer may be gated on the sequences of other
  consumers, so "journal and replicate, then run the business logic" is a graph of sequences
  with no further queues.
- **The producer is gated by the slowest consumer**: it may not claim a slot that the slowest
  sequence has not passed. That is the back-pressure.
- **Sequences are padded** against false sharing, and the ring size is a power of two.
- **Batching is natural**: a consumer that finds several published events handles them in one
  pass, and the handler is told when the batch ends.
- **The wait strategy is a choice between latency and CPU**: busy spin, yield, sleep or block
  on a condition variable. Only the blocking strategy uses a lock.
- **Single-producer and multi-producer sequencers are different algorithms**; the single one
  needs no compare-exchange to claim.

In Rust, the `disruptor` crate (4.4.0, August 2026) implements the pattern: single-producer
or multi-producer builders, managed consumer threads with optional core pinning or an event
polling API, batch publication, and `BusySpin` and `BusySpinWithSpinLoopHint` wait
strategies. It is not on the Playground; `references/crates.md` describes it from its
documentation.

When it fits: a pipeline with a fixed set of stages on dedicated cores, where every stage
must see every event in the same order. When it does not: work distribution to a pool (each
message to one worker), or consumers that come and go.

An SPSC ring is the degenerate case: one producer, one consumer, the consumer's sequence is
`head`. A chain of SPSC rings gives a pipeline too, but copies or moves each event between
stages, where the Disruptor leaves it in place.

## Measuring a queue

- **Latency per message, as a distribution**: time from just before `push` to just after
  `pop`, recorded into an HDR histogram, reported as p50, p99, p99.9, p99.99 and the maximum.
  Drive it at a fixed rate (an open loop), not as fast as possible: a closed loop slows down
  when the system slows down and hides the worst cases (coordinated omission). The method is
  in `.claude/skills/advanced-rust-engineering/references/low-latency-and-tail.md`.
- **Pin the threads** (and say so in the result). An unpinned benchmark of a spinning queue
  measures the scheduler.
- **Throughput benchmarks of queues mislead.** With both ends running flat out the queue is
  always full or always empty, which is neither the common case nor the worst case. Measure
  at the production rate and at a burst.
- **Cache-line traffic**: `perf c2c record` and `perf c2c report` on the benchmark show which
  lines bounce between cores and from which functions (`references/false-sharing.md`).
- **Compare with the simple thing**: a `Mutex<VecDeque<T>>` or `crossbeam-channel` under the
  same load. If the tail is not better, the lock-free queue is not paying for its review cost.
