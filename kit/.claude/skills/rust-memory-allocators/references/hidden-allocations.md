# Where Rust allocates, and how to prove it

Read this when a path must not allocate, when a profile shows time in `malloc`, `free` or
`realloc`, or when a review has to decide whether a change added heap traffic.

Checked on 2026-11-26, and again on 2026-12-07, against the standard library documentation for
Rust 1.100 and the documentation of each tool named. Every example was built and run on the
Rust Playground (stable 1.100.0, and again on 1.100.1), is clean under Clippy 0.1.100 and
unchanged by rustfmt, and was run under Miri with Stacked Borrows and with Tree Borrows (with
the loop counts reduced to fit the Playground's time limit).

## Why an allocation costs time on a hot path

An allocator call is a function call into code the caller does not control. What it can do:

- **Take the fast path.** A general-purpose allocator keeps per-thread caches of free blocks so
  that most calls touch no shared state (jemalloc calls it the tcache; its manual describes it
  under `opt.tcache`). Cost: a few branches and memory accesses. The block it returns may be cold
  in the cache.
- **Take the slow path.** The per-thread cache is empty or full, so the allocator takes a lock on
  shared state, or asks the kernel for memory with `mmap` or `brk`. glibc switches to `mmap` for
  requests at or above `M_MMAP_THRESHOLD` (`mallopt(3)`). Either way the hot path now contains a
  system call or a lock wait that it did not ask for.
- **Cause page faults.** Memory fresh from the kernel is not backed by physical pages until it is
  touched. The first write to each page traps into the kernel (a minor fault). Count them with
  `perf stat -e page-faults,minor-faults,major-faults`.
- **Free on another thread.** A block freed by a thread other than the one that allocated it has
  to travel back to its owner. How that is done, and what it costs, differs per allocator.

None of this has a fixed price. The standard library says only that the default global allocator
is unspecified (`std::alloc` module documentation), and every allocator's slow path depends on the
size class, the thread count and the history of the heap. So the rule for a latency-critical path
is about counts, which are exact, not about nanoseconds, which are not:

> State the number of allocator calls per operation as a design parameter. On the hot path the
> target is zero after warm-up. Prove it with a test, not by reading the code.

The slow path shows up in the tail, not in the mean. Look at p99.9, p99.99 and the maximum of the
operation's latency histogram (`.claude/skills/advanced-rust-engineering/references/low-latency-and-tail.md`).

## The forms that allocate

This program counts calls to the allocator (`alloc`, `alloc_zeroed` and `realloc`) made by the
current thread for the forms that most often hide in a hot loop. The counter is a thread-local
`Cell`: since Rust 1.93 the standard library guarantees that `thread_local!` does not itself use
the global allocator (`GlobalAlloc`, "Re-entrance").

```rust
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::hint::black_box;
use std::rc::Rc;
use std::sync::{Arc, mpsc};

thread_local! {
    /// Calls to `alloc`, `alloc_zeroed` and `realloc` made by this thread.
    static CALLS: Cell<u64> = const { Cell::new(0) };
}

fn note_call() {
    // `try_with`, not `with`: a panic inside the allocator would be undefined behaviour.
    // It fails only while this thread's locals are being destroyed; a call made then is
    // not counted, which is why its result is ignored.
    let _ = CALLS.try_with(|calls| calls.set(calls.get() + 1));
}

struct Counting;

// SAFETY: every method forwards its arguments unchanged to `System`, which upholds the
// `GlobalAlloc` contract. The counter is a thread-local `Cell`, which does not allocate.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note_call();
        // SAFETY: the caller upholds the contract of `alloc` for `layout`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note_call();
        // SAFETY: the caller upholds the contract of `alloc_zeroed` for `layout`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note_call();
        // SAFETY: the caller upholds the contract of `realloc`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` was allocated by `System` with `layout`.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Loop length for the growth rows.
const N: u32 = 1000;

/// Returns how many times `f` asked the allocator for memory on this thread.
fn allocator_calls(f: impl FnOnce()) -> u64 {
    let before = CALLS.with(Cell::get);
    f();
    CALLS.with(Cell::get) - before
}

fn main() {
    let id = black_box(42_u64);
    let name = black_box("order-book");
    let source = [1_u32, 2, 3, 4];
    let owned = String::from("a string longer than any inline buffer");
    let shared = Arc::new([0_u8; 64]);
    let mut reused = String::with_capacity(64);
    let mut out: Vec<u32> = Vec::with_capacity(16);
    let (unbounded_tx, unbounded_rx) = mpsc::channel::<u64>();
    let (bounded_tx, bounded_rx) = mpsc::sync_channel::<u64>(1024);

    let rows = [
        (
            "Box::new(id)",
            allocator_calls(|| drop(black_box(Box::new(id)))),
        ),
        (
            "Box::new(())",
            allocator_calls(|| drop(black_box(Box::new(())))),
        ),
        (
            "Vec::<u64>::new()",
            allocator_calls(|| drop(black_box(Vec::<u64>::new()))),
        ),
        (
            "String::new()",
            allocator_calls(|| drop(black_box(String::new()))),
        ),
        (
            "Vec::new() + 1000 pushes of u32",
            allocator_calls(|| {
                let mut v = Vec::new();
                for i in 0..N {
                    v.push(black_box(i));
                }
                black_box(&v);
            }),
        ),
        (
            "Vec::with_capacity(1000) + 1000 pushes",
            allocator_calls(|| {
                let mut v = Vec::with_capacity(1000);
                for i in 0..N {
                    v.push(black_box(i));
                }
                black_box(&v);
            }),
        ),
        (
            "String::new() + 1000 one-byte pushes",
            allocator_calls(|| {
                let mut s = String::new();
                for _ in 0..N {
                    s.push(black_box('x'));
                }
                black_box(&s);
            }),
        ),
        (
            "format!(\"id={id}\")",
            allocator_calls(|| drop(black_box(format!("id={id}")))),
        ),
        (
            "id.to_string()",
            allocator_calls(|| drop(black_box(id.to_string()))),
        ),
        (
            "name.to_owned()",
            allocator_calls(|| drop(black_box(name.to_owned()))),
        ),
        (
            "write! into a reused String",
            allocator_calls(|| {
                reused.clear();
                write!(reused, "id={id}").expect("writing to a String cannot fail");
                black_box(&reused);
            }),
        ),
        (
            "owned.clone()",
            allocator_calls(|| drop(black_box(owned.clone()))),
        ),
        (
            "source.iter().map(..).collect::<Vec<_>>()",
            allocator_calls(|| {
                drop(black_box(source.iter().map(|x| x + 1).collect::<Vec<_>>()));
            }),
        ),
        (
            "out.clear(); out.extend(..) on a reused Vec",
            allocator_calls(|| {
                out.clear();
                out.extend(source.iter().map(|x| x + 1));
                black_box(&out);
            }),
        ),
        (
            "Rc::new(id)",
            allocator_calls(|| drop(black_box(Rc::new(id)))),
        ),
        (
            "Arc::new([0u8; 64])",
            allocator_calls(|| drop(black_box(Arc::new([0_u8; 64])))),
        ),
        (
            "Arc::clone(&shared)",
            allocator_calls(|| drop(black_box(Arc::clone(&shared)))),
        ),
        (
            "Arc::<str>::from(name)",
            allocator_calls(|| drop(black_box(Arc::<str>::from(name)))),
        ),
        (
            "Box<dyn Fn> from a capturing closure",
            allocator_calls(|| {
                let boxed: Box<dyn Fn(u64) -> u64> = Box::new(move |x| x + id);
                black_box(boxed(1));
            }),
        ),
        (
            "Box<dyn Fn> from a non-capturing closure",
            allocator_calls(|| {
                let boxed: Box<dyn Fn(u64) -> u64> = Box::new(|x| x + 1);
                black_box(boxed(1));
            }),
        ),
        (
            "&dyn Fn call",
            allocator_calls(|| {
                let by_ref: &dyn Fn(u64) -> u64 = &|x| x + id;
                black_box(by_ref(1));
            }),
        ),
        (
            "HashMap::new()",
            allocator_calls(|| drop(black_box(HashMap::<u64, u64>::new()))),
        ),
        (
            "HashMap::new() + 1000 inserts",
            allocator_calls(|| {
                let mut map = HashMap::new();
                for i in 0..u64::from(N) {
                    map.insert(black_box(i), i);
                }
                black_box(&map);
            }),
        ),
        (
            "HashMap::with_capacity(1000) + 1000 inserts",
            allocator_calls(|| {
                let mut map = HashMap::with_capacity(1000);
                for i in 0..u64::from(N) {
                    map.insert(black_box(i), i);
                }
                black_box(&map);
            }),
        ),
        (
            "mpsc::channel: 1000 sends",
            allocator_calls(|| {
                for i in 0..u64::from(N) {
                    unbounded_tx.send(i).expect("the receiver is alive");
                }
            }),
        ),
        (
            "mpsc::sync_channel(1024): 1000 sends",
            allocator_calls(|| {
                for i in 0..u64::from(N) {
                    bounded_tx.send(i).expect("the receiver is alive");
                }
            }),
        ),
        (
            "std::thread::spawn + join (spawning thread only)",
            allocator_calls(|| {
                std::thread::spawn(|| ())
                    .join()
                    .expect("the thread does not panic");
            }),
        ),
    ];
    for (what, calls) in rows {
        println!("{calls:>3}  {what}");
    }
    drop((unbounded_rx, bounded_rx));
}
```

Output (Rust 1.100.0, x86-64 Linux, identical in debug and release builds; the same counts
again on 1.100.1, debug and release, on 2026-12-07):

```text
  1  Box::new(id)
  0  Box::new(())
  0  Vec::<u64>::new()
  0  String::new()
  9  Vec::new() + 1000 pushes of u32
  1  Vec::with_capacity(1000) + 1000 pushes
  8  String::new() + 1000 one-byte pushes
  1  format!("id={id}")
  1  id.to_string()
  1  name.to_owned()
  0  write! into a reused String
  1  owned.clone()
  1  source.iter().map(..).collect::<Vec<_>>()
  0  out.clear(); out.extend(..) on a reused Vec
  1  Rc::new(id)
  1  Arc::new([0u8; 64])
  0  Arc::clone(&shared)
  1  Arc::<str>::from(name)
  1  Box<dyn Fn> from a capturing closure
  0  Box<dyn Fn> from a non-capturing closure
  0  &dyn Fn call
  0  HashMap::new()
 10  HashMap::new() + 1000 inserts
  1  HashMap::with_capacity(1000) + 1000 inserts
 33  mpsc::channel: 1000 sends
  0  mpsc::sync_channel(1024): 1000 sends
  3  std::thread::spawn + join (spawning thread only)
```

What is guaranteed and what is only measured:

| Form | What the documentation guarantees | What the run above adds (Rust 1.100.0, not guaranteed) |
|---|---|---|
| `Box::new(x)` | Allocates for a value of non-zero size; a `Box` of a zero-sized value needs no allocation (`std::boxed`, "Memory layout") | |
| `Vec::new()`, `String::new()`, `HashMap::new()` | "Will not allocate" until the first element is inserted | |
| `Vec::push`, `String::push` | Never reallocates while `len < capacity`; reallocates when `len == capacity`; amortised O(1); **no particular growth strategy is promised** (`Vec`, "Guarantees") | The capacity doubles, and the first allocation holds 8 elements of size 1, 4 elements of up to 1024 bytes, and 1 above that (`alloc/src/raw_vec/mod.rs`): 9 calls for 1000 `u32`, 8 for 1000 bytes |
| `Vec::with_capacity(n)`, `vec![x; n]` | Requests exactly `n` elements from the allocator, with no rounding by `Vec` (`Vec`, "Guarantees") | 1 call |
| `format!`, `to_string`, `to_owned`, `String::from` | Return a new `String` | 1 call for a short value; a long formatted value can add `realloc` calls |
| `write!` into a `String` | Appends; allocates only when the capacity is exceeded | 0 once the buffer is large enough |
| `clone()` of `Vec`, `String`, `Box` | A deep copy into a new allocation | 1 call |
| `collect::<Vec<_>>()` | A new `Vec` | 1 call here, where the iterator reports its exact length |
| `clear()` then `extend` | `clear` "has no effect on the allocated capacity" (`Vec::clear`) | 0 once the capacity covers the input |
| `Rc::new`, `Arc::new`, `Arc::<str>::from` | One allocation that holds the counts and the value | 1 call |
| `Arc::clone`, dropping an `Arc` | No allocation. "Atomic operations are more expensive than ordinary memory accesses" (`Arc`, "Thread Safety") | 0 calls; the count is shared by every clone, so cores that clone the same `Arc` write the same cache line |
| `Rc::clone` | No allocation; a non-atomic increment | |
| `Box<dyn Trait>` | A `Box`: allocates unless the value is zero-sized | 1 call for a closure that captures, 0 for one that captures nothing |
| A call through `&dyn Trait` | No allocation | The cost is the indirect call and the inlining it prevents |
| `HashMap::insert` | Amortised; grows when the load limit is reached | 10 calls for 1000 inserts from empty, 1 after `with_capacity(1000)`. Each growth also hashes every key again and copies every entry into the new table (hashbrown 0.17 `resize_inner`) |
| `std::sync::mpsc::channel` (unbounded) | | 33 calls for 1000 sends: the queue grows in blocks |
| `std::sync::mpsc::sync_channel(n)` | "An internal buffer" of `n` messages; a full buffer blocks the sender | 0 calls for 1000 sends into a buffer of 1024 |
| `std::thread::spawn` | | 3 calls on the spawning thread; the new thread also needs a stack. Spawn threads at start-up, not per request |

Async code has its own entries. The same counter, on a Tokio current-thread runtime so that one
thread makes every call:

```rust
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::future::Future;
use std::hint::black_box;
use std::pin::Pin;

thread_local! {
    static CALLS: Cell<u64> = const { Cell::new(0) };
}

fn note_call() {
    // As above: `try_with` cannot panic, and a call during thread teardown is not counted.
    let _ = CALLS.try_with(|calls| calls.set(calls.get() + 1));
}

struct Counting;

// SAFETY: every method forwards its arguments unchanged to `System`.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note_call();
        // SAFETY: the caller upholds the contract of `alloc` for `layout`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note_call();
        // SAFETY: the caller upholds the contract of `realloc`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` was allocated by `System` with `layout`.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn calls_so_far() -> u64 {
    CALLS.with(Cell::get)
}

async fn add_one(x: u64) -> u64 {
    x + 1
}

fn boxed_add_one(x: u64) -> Pin<Box<dyn Future<Output = u64> + Send>> {
    Box::pin(add_one(x))
}

fn main() {
    // One thread, so every allocation the runtime makes is counted by this thread.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a current-thread runtime needs no OS resources");

    runtime.block_on(async {
        let before = calls_so_far();
        black_box(add_one(1).await);
        println!("{:>2}  async fn awaited in place", calls_so_far() - before);

        let before = calls_so_far();
        black_box(boxed_add_one(1).await);
        println!(
            "{:>2}  Pin<Box<dyn Future>> awaited",
            calls_so_far() - before
        );

        // The first spawn also pays for one-time set-up inside the runtime; measure the second.
        tokio::spawn(add_one(0))
            .await
            .expect("the task does not panic");
        let before = calls_so_far();
        let handle = tokio::spawn(add_one(1));
        black_box(handle.await.expect("the task does not panic"));
        println!("{:>2}  tokio::spawn + join", calls_so_far() - before);

        let (tx, mut rx) = tokio::sync::mpsc::channel::<u64>(1024);
        let before = calls_so_far();
        for i in 0..1000 {
            tx.send(i).await.expect("the receiver is alive");
        }
        println!(
            "{:>2}  tokio mpsc::channel(1024): 1000 sends",
            calls_so_far() - before
        );
        let before = calls_so_far();
        for _ in 0..1000 {
            black_box(rx.recv().await);
            tx.send(0).await.expect("the receiver is alive");
        }
        println!(
            "{:>2}  the same channel in steady state: 1000 recv + send",
            calls_so_far() - before
        );
    });
}
```

Output (Rust 1.100.0, tokio 1.54.1; the same again on 1.100.1, debug and release, on
2026-12-07; measured, not documented guarantees):

```text
 0  async fn awaited in place
 1  Pin<Box<dyn Future>> awaited
 1  tokio::spawn + join
32  tokio mpsc::channel(1024): 1000 sends
 1  the same channel in steady state: 1000 recv + send
```

- An `async fn` awaited in place is a state machine stored inside its caller's future. It does
  not allocate.
- `Box::pin(future)` allocates once per call. The `async-trait` macro (0.1) turns every async
  method into one that returns `Pin<Box<dyn Future + Send>>`, so each call of such a method
  allocates; `async fn` in traits (Rust 1.75) does not.
- `tokio::spawn` allocates the task once. A task per connection is fine; a task per message on a
  hot path is one allocation per message.
- A bounded Tokio channel still allocates as it fills: the bound limits how many messages wait, it
  does not preallocate their storage. For a queue that never allocates after construction, use a
  queue that "allocates a fixed-capacity buffer on construction", such as
  `crossbeam_queue::ArrayQueue` (crossbeam-queue 0.3).

## A test that fails when the hot path allocates

The standard library says that whether an allocation happens "is not part of the program
behavior": the optimiser may remove a `Box` it can prove unnecessary or merge two allocations
(`GlobalAlloc`, "The `#[global_allocator]` attribute"). Two consequences for tests:

- An assertion of **zero** calls is robust. The optimiser removes allocator calls, it never adds
  them.
- An assertion of an **exact non-zero** count can change with the optimisation level or the
  compiler version. Use it for documentation of intent, and expect to update it.

```rust
// tests/hot_path_allocations.rs
// An integration test file is its own binary, so this allocator counts only this file.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::fmt::Write as _;

thread_local! {
    static CALLS: Cell<u64> = const { Cell::new(0) };
    static BYTES: Cell<u64> = const { Cell::new(0) };
}

fn note(size: usize) {
    // `try_with`, not `with`: a panic inside the allocator would be undefined behaviour.
    // It fails only while this thread's locals are being destroyed; a call made then is
    // not counted, which is why the results are ignored.
    let _ = CALLS.try_with(|calls| calls.set(calls.get() + 1));
    let _ = BYTES.try_with(|bytes| bytes.set(bytes.get() + size as u64));
}

struct Counting;

// SAFETY: every method forwards its arguments unchanged to `System`.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note(layout.size());
        // SAFETY: the caller upholds the contract of `alloc` for `layout`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note(layout.size());
        // SAFETY: the caller upholds the contract of `alloc_zeroed` for `layout`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note(new_size);
        // SAFETY: the caller upholds the contract of `realloc`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` was allocated by `System` with `layout`.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// What one closure asked of the allocator, on the calling thread.
#[derive(Debug, PartialEq, Eq)]
struct Asked {
    calls: u64,
    bytes: u64,
}

fn measure<R>(f: impl FnOnce() -> R) -> (Asked, R) {
    let (calls, bytes) = (CALLS.with(Cell::get), BYTES.with(Cell::get));
    let result = f();
    let asked = Asked {
        calls: CALLS.with(Cell::get) - calls,
        bytes: BYTES.with(Cell::get) - bytes,
    };
    (asked, result)
}

// The code under test. In a real repository it lives in the library crate.
struct Order {
    id: u64,
    price_ticks: i64,
    quantity: u32,
}

/// Writes one line per order into `out`. `out` is cleared first and keeps its capacity.
fn encode(orders: &[Order], out: &mut String) {
    out.clear();
    for order in orders {
        writeln!(out, "{},{},{}", order.id, order.price_ticks, order.quantity)
            .expect("writing to a String cannot fail");
    }
}

#[test]
fn encode_does_not_allocate_once_the_buffer_is_warm() {
    let orders: Vec<Order> = (0..64)
        .map(|i| Order {
            id: i,
            price_ticks: 10_000 + i as i64,
            quantity: 100,
        })
        .collect();
    let mut out = String::new();

    // First call: the buffer grows. This is the cost a cold start pays.
    let (cold, ()) = measure(|| encode(&orders, &mut out));
    assert!(cold.calls > 0);

    // Every later call must reuse the buffer.
    for _ in 0..100 {
        let (warm, ()) = measure(|| encode(&orders, &mut out));
        assert_eq!(warm, Asked { calls: 0, bytes: 0 });
    }
}

#[test]
fn the_counter_sees_an_allocation() {
    // Guards the guard: if the allocator were not installed, the test above would pass
    // for the wrong reason.
    let (asked, boxed) = measure(|| std::hint::black_box(Box::new(7_u64)));
    assert_eq!(asked, Asked { calls: 1, bytes: 8 });
    drop(boxed);
}
```

How to use it:

- **One file per measured path**, under `tests/`. Each integration test file is its own process
  with its own `#[global_allocator]`, so the counter does not leak into other tests. Only one
  `#[global_allocator]` may exist in a crate graph (`std::alloc`).
- **The counter is per thread.** The test harness and other tests allocate on their own threads
  and are not counted. If the code under test hands work to another thread, count on that thread
  or switch to a process-wide `AtomicU64` and run with `--test-threads=1`.
- **Warm up first.** Buffers grow, lazy statics initialise and thread-locals are created on first
  use. Assert on the calls after those.
- **Test the guard.** The second test proves that the allocator is installed; without it a
  missing `#[global_allocator]` would make the first test pass for the wrong reason.
- **Run it in release mode too** (`cargo test --release`): that is the code that ships.
- On the Playground this file was built as a library with tests, which also builds it without
  `cfg(test)` and reports the helpers as unused. In a `tests/` file that build does not exist.

## Tools that show where allocations come from

A count tells you that a path allocates. These tools tell you where. The user runs them; each
needs a build with debug information (`debug = 1` or more in the profile being measured).

### `dhat` (the crate, also called dhat-rs), version 0.3.3

A global allocator that wraps the system allocator, records every allocation with its backtrace
and writes `dhat-heap.json` when the profiler is dropped. Its documentation opens with a warning
that the crate is experimental and that its maintenance is not a priority of its author; the last
release is from February 2024. It works on any platform.

```rust
// not compiled: dhat is not on the Rust Playground. Names checked against dhat 0.3.3 on docs.rs.
// Cargo.toml: dhat = "0.3"; [features] dhat-heap = []; [profile.release] debug = 1
#[cfg(feature = "dhat-heap")]
#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

fn main() {
    // Recording covers the lifetime of this value. The report is written when it drops, so a
    // call to `std::process::exit` skips it.
    #[cfg(feature = "dhat-heap")]
    let _profiler = dhat::Profiler::new_heap();

    let squares: Vec<u64> = (0..1000).map(|x| x * x).collect();
    println!("{}", squares.len());
}
```

The user runs `cargo run --release --features dhat-heap` and loads `dhat-heap.json` in DHAT's
viewer (`dh_view.html`, version 3.17 or later, which ships with Valgrind and is also hosted
online). The viewer shows a tree of allocation sites with total bytes, total blocks, peak and
lifetime per site. "Block" is DHAT's word for an allocation.

The crate also has a testing mode: `dhat::Profiler::builder().testing().build()`, then
`dhat::HeapStats::get()` returns `total_blocks`, `total_bytes`, `curr_blocks`, `curr_bytes`,
`max_blocks` and `max_bytes`, and `dhat::assert_eq!` saves the profile when the assertion fails.
Its documentation asks for one such test per integration test file, because the statistics are
process-wide and the test harness itself allocates. The counting allocator above has no such
limit because it counts per thread.

### Valgrind DHAT and Massif

No rebuild is needed: `valgrind --tool=dhat ./target/release/app` writes `dhat.out.<pid>` for the
same viewer and also records reads and writes per block, which the crate cannot.
`valgrind --tool=massif` records heap size over time (`ms_print massif.out.<pid>`). Both run the
program on a simulated CPU, far slower than real time, so they answer "where" and "how much", not
"how long". Valgrind intercepts `malloc`; see the note on statically linked allocators below.

### heaptrack (Linux)

`heaptrack ./target/release/app` traces every allocation with its stack and writes a compressed
data file; `heaptrack --pid <pid>` attaches to a running process through GDB. Analyse with
`heaptrack_gui <file>` or `heaptrack_print <file>`. It reports the call sites with the most
allocations, the most temporary allocations (freed straight after), the peak, and what was never
freed. Its README states the limit: it sees `malloc` and related functions, so memory that a pool
or arena takes with `mmap` and hands out itself is invisible unless the pool is annotated.

### Bytehound (Linux): maintained no longer

`LD_PRELOAD=./libbytehound.so ./app`, then `bytehound server memory-profiling_*.dat` for a web
interface. It records every allocation and deallocation and can export heaptrack and flame-graph
formats. Status on 2026-11-26, unchanged on 2026-12-07: the last release is 0.11.0 (November
2022), the last commit is from July 2023, and it is not published on crates.io. Its README says it needs a nightly
toolchain to build and supports jemalloc only on AMD64 through the old `jemallocator` crate.
Prefer heaptrack or jemalloc profiling for new work.

### `perf` (Linux)

`perf` does not know about allocations, but it sees their consequences and can probe the
allocator:

```bash
# Page faults and the time they take, for a running process:
perf stat -e page-faults,minor-faults,major-faults -p <pid> -- sleep 10

# Which system calls the process makes (mmap, munmap, brk and madvise are the allocator's).
# Stop it with Ctrl-C to get the per-thread summary:
perf trace -s -p <pid>

# A probe on malloc in the C library, then call stacks for every hit:
perf probe -x /lib/x86_64-linux-gnu/libc.so.6 malloc
perf record -e probe_libc:malloc -g -p <pid> -- sleep 10
perf report
```

`perf probe -x <path> <function>` adds a user-space probe on a function of that executable or
library; the event group is `probe_<name>` (`perf-probe(1)`). The library path differs per
distribution. The user runs these; adding probes and attaching to a process usually need elevated
privileges. In a CPU profile (`perf record -g`), the time under `malloc`, `free` and `realloc`,
under the `mmap` and `munmap` system calls and under the kernel's page-fault handler is
allocation cost.

### jemalloc heap profiling through `tikv-jemallocator` 0.8

jemalloc samples allocations (by default one sample per 512 KiB allocated, `opt.lg_prof_sample`),
so it can stay on in production. With `tikv-jemallocator` as the global allocator:

1. Build with the crate's `profiling` feature. It compiles the support in; it does not turn
   profiling on.
2. Turn it on before jemalloc initialises, through the environment variable
   `_RJEM_MALLOC_CONF=prof:true,prof_active:true,lg_prof_sample:19`. The name has the `_RJEM_`
   prefix because the crate builds jemalloc with prefixed symbols unless the feature
   `unprefixed_malloc_on_supported_platforms` is on; then it is `MALLOC_CONF`.
3. Dump a profile with jemalloc's `prof.dump` control (the `raw` module of `tikv-jemalloc-ctl`
   reaches any control by name), or periodically with `lg_prof_interval`, and read it with
   `jeprof`. `jeprof --base=<first> <binary> <second>`
   shows what was allocated between two dumps and is still live: the leak candidates.
4. The `jemalloc_pprof` crate (0.9, Linux only) converts the profile to the pprof format so that
   a service can serve it over HTTP.

The `tikv-jemalloc-sys` README warns that the default gcc-based unwinder has a known livelock in
multi-threaded programs and offers the feature `profiling_libunwind` instead.

### Which tool sees which allocator

`heaptrack`, Bytehound, Valgrind and a `perf` probe on libc all watch the C library's `malloc`.
With the default global allocator on Linux that is what Rust calls (`System` "is based on
`malloc` on Unix platforms"). A statically linked jemalloc or mimalloc with prefixed symbols does
not go through libc's `malloc`, so those tools see nothing: profile with the allocator's own
profiler, or switch the binary back to `System` for the profiling run. `dhat` and the counting
allocator replace the global allocator, so they cannot be combined with another one in the same
build.

## Lints that catch some of it (Clippy 0.1.100)

| Lint | Group | Catches |
|---|---|---|
| `unnecessary_to_owned` | `perf`, warns by default | `to_owned`, `to_vec`, `to_string` where a borrow would do |
| `useless_vec` | `perf` | `vec![..]` where an array works |
| `vec_init_then_push` | `perf` | `Vec::new()` followed at once by a run of `push` calls |
| `slow_vector_initialization` | `perf` | A zero-filled vector built more slowly than `vec![0; n]` does it |
| `box_collection`, `redundant_allocation` | `perf` | `Box<Vec<T>>`, `Rc<Box<T>>` and similar double indirection |
| `to_string_in_format_args` | `perf` | `format!("{}", x.to_string())` |
| `drain_collect`, `extend_with_drain` | `perf` | `drain(..).collect()` of a whole collection where `mem::take` moves it; `extend(b.drain(..))` where `append` does |
| `format_push_string`, `format_collect`, `inefficient_to_string` | `pedantic`, off by default | `s += &format!(..)` and relatives |
| `assigning_clones` | `pedantic` | `a = b.clone()` where `a.clone_from(&b)` can reuse `a`'s buffer |
| `large_futures`, `large_stack_arrays` | `pedantic` | Futures and arrays large enough to matter on the stack |
| `redundant_clone`, `needless_collect` | `nursery`, off by default | A clone or collect whose result is only read once |

No lint proves a path allocation-free. The counting test does.
