# Review checklist: allocation regressions, leaks, fragmentation

Use this when reviewing a change to a latency-critical path, and when a service's memory grows
and someone has to say whether it is a leak. The first section is the list; the rest is the
evidence behind each item and how to get it.

Examples were built and run on the Rust Playground (stable 1.100.0, edition 2024, and again on
1.100.1 on 2026-12-07), are clean under Clippy 0.1.100 and unchanged by rustfmt. The FFI example
was run under Miri, with Stacked Borrows and with Tree Borrows, without a finding; the leak
example was run under Miri with both models to show its leak report; the last example calls a
glibc function (`malloc_trim`) that Miri does not support.

## The checklist

**Allocation on the hot path**

- [ ] Does the change add `Box::new`, `Vec::new` with pushes, `String` building, `format!`,
      `to_string`, `to_owned`, `to_vec`, `clone` of an owned type, `collect`, `Arc::new`,
      `Rc::new`, `Box<dyn Trait>`, a boxed future or a `spawn` to code that runs per message?
      (`hidden-allocations.md` has the table.)
- [ ] Is every buffer on the path created outside the loop, with a capacity taken from a
      measurement, and reused with `clear`?
- [ ] Do functions on the path take `&str`, `&[T]` and `&mut` buffers, and return views or
      fill the caller's buffer?
- [ ] Can any collection on the path grow without bound, or grow at all after start-up? What
      happens when a pool, arena or bounded queue is full: is that case handled and tested?
- [ ] Is there an allocation-count test for the path, and does it still pass in release mode?
- [ ] Does the change take a lock, make a system call or touch memory that was never faulted
      in (`os-memory.md`)?

**Ownership and leaks**

- [ ] Any new `Rc` or `Arc` that points back to its owner? The back edge must be `Weak`.
- [ ] Any `Arc<Mutex<..>>` or `Rc<RefCell<..>>` graph where two values hold each other?
- [ ] Any `mem::forget`, `Box::leak`, `ManuallyDrop`, `into_raw` without the matching
      `from_raw` on every path, including the error paths?
- [ ] Any spawned task or thread whose handle is dropped? Who stops it, and what does it keep
      alive?
- [ ] Any cache, map, registry or channel that gains entries and has no bound, no expiry and
      no removal on disconnect?
- [ ] Across FFI: is every pointer freed by the allocator that produced it, exactly once?

**Layout**

- [ ] Did a hot struct grow? Is there a size assertion, and did the change have to update it?
- [ ] New `repr(packed)`: is it `repr(C, packed)`, and is there no reference to a field?
- [ ] New `unsafe` cast from bytes to a type: could `zerocopy` or `bytemuck` do it with checks?

**Evidence**

- [ ] Is there a before-and-after measurement: allocation counts, the latency distribution up
      to p99.99 and the maximum, and the resident set size over a soak run?

## Allocation regressions

A regression here is a change in a count, so it can be tested exactly:

1. Keep one allocation-count test per hot operation (`hidden-allocations.md`). It fails the
   build when someone adds a `format!` to the path.
2. In review, read the diff for the forms in the checklist and ask for the count when unsure:
   the counting allocator answers in a minute.
3. For a path that may allocate a known amount (start-up, a slow path), assert an upper bound on
   calls and bytes, so that growth is a decision and not an accident.
4. Watch the capacity as well as the count: a buffer that reallocates once per million messages
   passes a short test. Log or export the capacities of long-lived buffers and pools, and their
   high-water marks, and compare them after a soak run.

## Leaks that safe Rust allows

Leaking memory is safe in Rust: `mem::forget` is a safe function, and the standard library
documents that a cycle of `Rc` or `Arc` pointers "will never be deallocated". The compiler does
not look for either.

```rust
#![forbid(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

thread_local! {
    /// How many `Node` values are alive on this thread.
    static LIVE_NODES: Cell<usize> = const { Cell::new(0) };
}

fn live_nodes() -> usize {
    LIVE_NODES.with(Cell::get)
}

/// A tree node. The child owns nothing upward: `parent` is `Weak`.
struct Node {
    name: &'static str,
    parent: RefCell<Weak<Node>>,
    children: RefCell<Vec<Rc<Node>>>,
    /// Only used to build the leaking cycle below.
    strong_parent: RefCell<Option<Rc<Node>>>,
}

impl Node {
    fn new(name: &'static str) -> Rc<Self> {
        LIVE_NODES.with(|live| live.set(live.get() + 1));
        Rc::new(Self {
            name,
            parent: RefCell::new(Weak::new()),
            children: RefCell::new(Vec::new()),
            strong_parent: RefCell::new(None),
        })
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        LIVE_NODES.with(|live| live.set(live.get() - 1));
    }
}

fn main() {
    // Correct: parent owns child (strong), child points back (weak). Dropping the root
    // frees everything.
    {
        let root = Node::new("root");
        let leaf = Node::new("leaf");
        *leaf.parent.borrow_mut() = Rc::downgrade(&root);
        root.children.borrow_mut().push(Rc::clone(&leaf));

        let parent = leaf.parent.borrow().upgrade().expect("the root is alive");
        assert_eq!(parent.name, "root");
        assert_eq!((Rc::strong_count(&root), Rc::weak_count(&root)), (2, 1));
        assert_eq!(live_nodes(), 2);
    }
    assert_eq!(live_nodes(), 0);

    // Leak 1: a strong reference in both directions. Each node keeps the other's count
    // above zero, so neither destructor ever runs. No `unsafe`, no warning.
    {
        let root = Node::new("root");
        let leaf = Node::new("leaf");
        root.children.borrow_mut().push(Rc::clone(&leaf));
        *leaf.strong_parent.borrow_mut() = Some(Rc::clone(&root));
    }
    assert_eq!(live_nodes(), 2); // still alive, and unreachable

    // A weak pointer does not keep the value alive, but it does keep the allocation: the
    // memory of the `Rc` block is returned only when the last `Weak` is gone.
    let observer: Weak<Node> = {
        let node = Node::new("short-lived");
        Rc::downgrade(&node)
    };
    assert_eq!(live_nodes(), 2); // the value was dropped (the count is back to the leak's 2)
    assert!(observer.upgrade().is_none());
    assert_eq!(observer.strong_count(), 0);

    // Leak 2: `mem::forget` and `Box::leak` are safe functions. The destructor does not
    // run and the memory is never returned.
    std::mem::forget(Node::new("forgotten"));
    let leaked: &'static mut Vec<u8> = Box::leak(Box::new(vec![0_u8; 1024]));
    leaked[0] = 1;
    assert_eq!(live_nodes(), 3);

    // Leak 3, the common one: a collection that only grows. Nothing is unreachable, so no
    // tool calls it a leak; the process just gets bigger.
    let mut seen_ids: Vec<u64> = Vec::new();
    for id in 0..10_000 {
        seen_ids.push(id); // never removed, never bounded
    }
    assert_eq!(seen_ids.len(), 10_000);
}
```

Run under Miri (with Stacked Borrows and with Tree Borrows alike), this program ends with
`error: memory leaked` and a backtrace for each of six
blocks still allocated at exit: the two nodes of the cycle and the vector that links them, the
forgotten node, and the `Box::leak` value with its buffer. That is the intended result, and it
makes Miri a leak test for whatever the test suite exercises. Miri does not report memory that
a `static` still points to, and it has nothing to say about the growing vector, which is freed
normally at the end of `main`.

| Leak | How it happens | Fix |
|---|---|---|
| Reference cycle | Two `Rc` or `Arc` values hold each other, directly or through a collection or a closure stored in one of them | Decide who owns whom. The owner holds `Rc`/`Arc`; the back-reference is `Weak` and is upgraded at each use. `Rc::new_cyclic` builds a self-referencing value correctly |
| `Weak` that outlives its value | The value is dropped, but the allocation that held it stays until the last `Weak` is gone (`Weak` documentation) | Do not keep `Weak` pointers to large values in long-lived tables; remove them when `upgrade` fails |
| `mem::forget`, `Box::leak`, `Vec::leak`, `ManuallyDrop` | Deliberate. Each has valid uses: start-up data that lives for the whole process, handing ownership across FFI | One comment that says who frees it, or that nothing does and why. Clippy's `mem_forget` (group `restriction`) flags the first |
| Detached task or thread | A dropped `JoinHandle` detaches; the task runs on and keeps what it captured | Own the task: `JoinSet`, an `AbortHandle`, or a cancellation token checked in the loop |
| Unbounded collection | A map keyed by client, order or session with no removal; an unbounded channel whose consumer is slower than its producer | A bound, an expiry or removal on the closing event. Use bounded channels and decide what a full queue means |
| Arena that never resets | A long-lived arena that is only appended to | Tie the arena to a scope that ends (request, batch), or use a pool |
| FFI mismatch | Memory from C never freed, or freed by the wrong allocator | See "FFI" below |

A detached task, compiled with tokio 1.54.1:

```rust
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinSet;

/// Per-connection state that a background task keeps alive.
struct Session {
    buffer: Vec<u8>,
}

/// A task with no way out: it holds its `Arc<Session>` for as long as it runs.
async fn heartbeat(session: Arc<Session>) {
    loop {
        tokio::time::sleep(Duration::from_millis(1)).await;
        std::hint::black_box(session.buffer.len());
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    // Leak: dropping a `JoinHandle` detaches the task; it does not stop it. The session,
    // its 64 KiB buffer and the task itself stay allocated for the life of the runtime.
    let leaked = Arc::new(Session {
        buffer: vec![0; 64 * 1024],
    });
    drop(tokio::spawn(heartbeat(Arc::clone(&leaked))));
    tokio::task::yield_now().await; // let the task start
    assert_eq!(Arc::strong_count(&leaked), 2); // the detached task still holds it

    // Owned: a `JoinSet` aborts its tasks when it is dropped, so the task's lifetime is
    // the lifetime of the value that owns the set.
    let owned = Arc::new(Session {
        buffer: vec![0; 64 * 1024],
    });
    let mut tasks = JoinSet::new();
    tasks.spawn(heartbeat(Arc::clone(&owned)));
    tokio::task::yield_now().await; // let the task start
    assert_eq!(Arc::strong_count(&owned), 2);

    tasks.shutdown().await; // abort every task and wait until each has been dropped
    assert_eq!(Arc::strong_count(&owned), 1);
}
```

The documentation of `JoinHandle` says it "detaches the associated task when it is dropped",
and that of `JoinSet` that dropping the set aborts all its tasks.

## FFI: free with the allocator that allocated

Rust's global allocator and the C library's `malloc` are two allocators even when one is built
on the other: the documentation of `System` says "it is not valid to mix use of the backing
system allocator with `System`". The rules:

- Memory returned by a C function is freed by the function the C library documents for it
  (often `free`, sometimes the library's own release function). Never build a `Box`, `Vec` or
  `String` from it.
- Memory allocated by Rust and handed to C comes back to Rust to be freed: export a release
  function. `Box::into_raw` pairs with `Box::from_raw`, `CString::into_raw` with
  `CString::from_raw`, `Vec::into_raw_parts` (Rust 1.93; before that, pointer, length and
  capacity taken separately) with `Vec::from_raw_parts`.
- Wrap each foreign pointer in a type whose `Drop` calls the right release function, so that
  every early return and every `?` frees it.

```rust
// Ownership across an FFI boundary: memory goes back to the allocator it came from.
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::NonNull;

/// A buffer allocated by C's `malloc`. Freed with C's `free`, never with `Box` or `Vec`.
struct CBuffer {
    start: NonNull<u8>,
    len: usize,
}

impl CBuffer {
    fn zeroed(len: usize) -> Option<Self> {
        // SAFETY: `calloc` has no preconditions; it returns null on failure.
        let raw = unsafe { libc::calloc(len.max(1), 1) };
        Some(Self {
            start: NonNull::new(raw.cast::<u8>())?,
            len,
        })
    }

    fn as_mut_slice(&mut self) -> &mut [u8] {
        // SAFETY: `start` points to at least `len` bytes that `calloc` zero-initialised, and
        // `&mut self` makes this the only reference to them.
        unsafe { std::slice::from_raw_parts_mut(self.start.as_ptr(), self.len) }
    }
}

impl Drop for CBuffer {
    fn drop(&mut self) {
        // SAFETY: `start` came from `calloc` and is freed exactly once, here.
        unsafe { libc::free(self.start.as_ptr().cast::<c_void>()) };
    }
}

/// Stands in for a C function that takes ownership of nothing: it only reads the string.
///
/// # Safety
///
/// `text` must point to a NUL-terminated string that stays valid for the call.
unsafe extern "C" fn c_strlen_like(text: *const c_char) -> usize {
    // SAFETY: guaranteed by the caller.
    unsafe { CStr::from_ptr(text) }.to_bytes().len()
}

fn main() {
    // C memory: wrapped so that the matching `free` cannot be forgotten.
    let mut buffer = CBuffer::zeroed(64).expect("calloc returned null");
    buffer.as_mut_slice()[..2].copy_from_slice(b"ok");
    assert_eq!(&buffer.as_mut_slice()[..3], b"ok\0");

    // Rust memory lent to C for the duration of a call: keep the `CString` alive and pass
    // `as_ptr()`. Ownership never leaves Rust.
    let symbol = CString::new("EURUSD").expect("no interior NUL byte");
    // SAFETY: `symbol` is a live, NUL-terminated string for the whole call.
    assert_eq!(unsafe { c_strlen_like(symbol.as_ptr()) }, 6);

    // Rust memory handed to C to keep: `into_raw` gives up ownership. It must come back
    // through `CString::from_raw`, with the length unchanged. `free(ptr)` in C would hand
    // Rust's allocation to the C allocator.
    let raw: *mut c_char = CString::new("order-42")
        .expect("no interior NUL byte")
        .into_raw();
    // ... C stores `raw`, and later calls the Rust release function with it ...
    // SAFETY: `raw` came from `CString::into_raw` above and is reclaimed exactly once.
    drop(unsafe { CString::from_raw(raw) });

    // The same pairing for any Rust value behind an opaque handle.
    let handle: *mut Vec<u64> = Box::into_raw(Box::new(vec![1, 2, 3]));
    // SAFETY: `handle` came from `Box::into_raw` above and is reclaimed exactly once.
    let restored = unsafe { Box::from_raw(handle) };
    assert_eq!(restored.len(), 3);
}
```

## Leak, growth or fragmentation?

"Memory keeps growing" has four different causes, and the fix differs for each:

| What grows | Live heap bytes | Resident set size (RSS) | Meaning |
|---|---|---|---|
| Unreachable blocks | Grows | Grows | A true leak: a cycle, a forgotten value, an FFI block never freed |
| Reachable blocks | Grows | Grows | Unbounded growth: a cache or queue with no limit. Leak checkers that look for unreachable memory report nothing |
| Nothing | Flat | Grows, then levels off | The allocator keeps freed memory for reuse, or cannot return it because live blocks are scattered through it: fragmentation and retention |
| Nothing | Flat | Flat, but far above live bytes | Peak usage in the past; the high-water mark stays resident |

So the first measurement is always two numbers over time: what the program has allocated and
not freed, and what the kernel says is resident.

```rust
// Linux with glibc. Live heap bytes versus resident set size while a heap fragments.
use std::alloc::{GlobalAlloc, Layout, System};
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

static LIVE: AtomicUsize = AtomicUsize::new(0);

struct Tracking;

// SAFETY: every method forwards its arguments unchanged to `System`; the counter is atomic.
unsafe impl GlobalAlloc for Tracking {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller upholds the contract of `alloc` for `layout`.
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            LIVE.fetch_add(layout.size(), Ordering::Relaxed);
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` was allocated by `System` with `layout`.
        unsafe { System.dealloc(ptr, layout) };
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
    }
}

#[global_allocator]
static GLOBAL: Tracking = Tracking;

/// Resident set size in KiB, from the `VmRSS` line of `/proc/self/status`.
fn resident_kib() -> Option<usize> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("VmRSS:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

fn report(stage: &str) {
    let live_kib = LIVE.load(Ordering::Relaxed) / 1024;
    let resident = resident_kib().map_or_else(|| "unknown".to_owned(), |kib| kib.to_string());
    println!("{stage:<32} live heap {live_kib:>7} KiB   resident {resident:>7} KiB");
}

fn main() {
    report("start");

    // 200 000 blocks of 256 bytes: about 49 MiB of small allocations.
    let mut blocks: Vec<Option<Box<[u8; 256]>>> = (0..200_000)
        .map(|i| Some(Box::new([i as u8; 256])))
        .collect();
    report("after allocating");

    // Free every second block. Half of the bytes are free again, but each free block sits
    // between two live ones, so no whole page can go back to the kernel.
    for slot in blocks.iter_mut().step_by(2) {
        *slot = None;
    }
    report("after freeing every 2nd block");

    // Free everything. Whether the memory goes back now is the allocator's decision.
    blocks.clear();
    blocks.shrink_to_fit();
    report("after freeing everything");

    // glibc only: ask the allocator to return free memory to the kernel.
    // SAFETY: `malloc_trim` has no preconditions.
    unsafe { libc::malloc_trim(0) };
    report("after malloc_trim(0)");
}
```

Output on the Playground (Rust 1.100.1, x86-64 Linux, glibc, run on 2026-12-07; a run on
1.100.0 gave the same live-heap figures and resident sizes within 70 KiB of these; the numbers
are from those runs and will differ elsewhere):

```text
start                            live heap       0 KiB   resident    2088 KiB
after allocating                 live heap   51564 KiB   resident   56780 KiB
after freeing every 2nd block    live heap   26564 KiB   resident   56784 KiB
after freeing everything         live heap       1 KiB   resident   55220 KiB
after malloc_trim(0)             live heap       1 KiB   resident    2096 KiB
```

Reading it:

- After every second block is freed, the live heap halves and the RSS does not move. Each free
  block lies between two live ones, so no page is entirely free. A monitoring graph of RSS
  alone would call this a leak; it is fragmentation.
- After everything is freed, the RSS is still about 54 MiB (55 220 KiB): this allocator kept
  the memory. Only the
  explicit `malloc_trim(0)` returned it (`malloc_trim(3)`: it "attempts to release free memory
  from the heap").
- Nothing here is a bug in the program. Whether it matters depends on the memory limit the
  process runs under. A cgroup limit (`memory.max`) counts the memory the group is using, and
  the kernel's OOM killer acts when that reaches the limit (kernel document "Control Group v2");
  the allocator's idea of what is live plays no part.

Where to read each number:

| Number | Source |
|---|---|
| Resident set size, its peak, anonymous part | `VmRSS`, `VmHWM`, `RssAnon` in `/proc/<pid>/status` (`proc_pid_status(5)` notes that these values are approximate) |
| Per-mapping detail, proportional share | `/proc/<pid>/smaps` (`Rss`, `Pss`, `AnonHugePages`) |
| Live heap bytes, any allocator | A tracking `GlobalAlloc` wrapper (`allocator-traits.md`) |
| glibc heap | `mallinfo2()`: `uordblks` (bytes in use), `fordblks` (bytes free), `hblkhd` (bytes in `mmap`ed blocks), `keepcost` (releasable at the top); `malloc_info()` for XML per arena |
| jemalloc | `tikv-jemalloc-ctl` `stats::{allocated, active, resident, mapped, retained}`, after `epoch::advance()`; needs the `stats` feature |

For jemalloc the three figures separate the cases directly (jemalloc manual): `stats.allocated`
is what the program holds; `stats.active` is the pages that back it, so `active - allocated` is
space lost inside pages; `stats.resident` adds metadata and unused dirty pages that have not
been purged yet, so `resident - active` is mostly retention, governed by `dirty_decay_ms`
(10 seconds by default) and `muzzy_decay_ms`.

What to do for each cause:

- **True leak**: find the allocation site. Miri or Valgrind Memcheck (`--leak-check=full`:
  "definitely lost" blocks) for what a test can reproduce; LeakSanitizer through
  `-Zsanitizer=leak` on a nightly toolchain (the sanitizer flags are still unstable in rustc);
  for a running service, two jemalloc heap profiles compared with `jeprof --base`, or heaptrack
  (`hidden-allocations.md`).
- **Unbounded growth**: the same profiles show the site; the fix is a bound.
- **Fragmentation**: reduce the mixing of lifetimes. Allocate long-lived data at start-up,
  before the churn begins; give short-lived data its own arena or pool so that it never
  interleaves with long-lived blocks; keep sizes uniform (a pool per size class). An allocator
  with size-class segregation changes the picture, which is a reason to measure another global
  allocator under the same load.
- **Retention**: decide whether returning memory matters. For a service with a fixed memory
  budget it usually does not, and purging costs system calls. If it does: jemalloc's decay
  settings and background threads, glibc's `M_TRIM_THRESHOLD` and `M_ARENA_MAX` (`mallopt(3)`),
  or an explicit trim at a quiet moment. Tuning is a decision for the repo's owner.

A soak test is the tool that finds all four: run production-shaped load for hours, record live
bytes, RSS, pool and buffer high-water marks and the latency distribution at intervals, and
require every curve to be flat after warm-up.
