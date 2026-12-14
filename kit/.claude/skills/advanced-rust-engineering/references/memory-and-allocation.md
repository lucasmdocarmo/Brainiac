# Domain 3 — Memory Layout and Allocation

Read this whenever the question involves heap traffic, struct size, arenas, or an
allocation-free requirement.

## Layout and `repr`

Default `repr(Rust)` leaves field order unspecified and gives no ABI guarantee; rustc
uses that freedom to reorder fields and reduce padding. That reordering is a feature
— it is why Rust structs are often smaller than the equivalent C struct — and a
hazard the moment the bytes cross an FFI or wire boundary.

| Attribute | Guarantee | Use |
| --- | --- | --- |
| `repr(Rust)` | None; fields may be reordered | Everything internal |
| `repr(C)` | C layout, declaration order, C padding | FFI, mmap'd structures, on-disk formats |
| `repr(transparent)` | Same layout and ABI as the single field that is not a zero-sized, align-1 type | Newtypes crossing FFI or needing the payload's ABI |
| `repr(C, packed)` | Declaration order, no padding; **creates unaligned fields**. `packed` alone does not fix the field order | Wire formats only; a reference to an unaligned field is rejected (E0793) because it would be undefined behavior: copy the field, or use `&raw const` (Rust 1.82; `addr_of!` before) with `read_unaligned` |
| `repr(align(64))` | Raises alignment | Cache-line isolation against false sharing |
| `repr(u8)` on enum | Fixed discriminant type | FFI enums, compact tagging |

Check what you actually got:

```rust
// edition 2024, stable
// Declared small, large, medium on purpose: it shows what the default layout does with it.
#[expect(
    dead_code,
    reason = "only the layout is inspected, the fields are never read"
)]
struct Order {
    side: u8,
    id: u64,
    qty: u32,
}

fn main() {
    // No import: `size_of` and `align_of` are in the prelude since Rust 1.80.
    println!("size={} align={}", size_of::<Order>(), align_of::<Order>());
}
```

```bash
cargo run --release
```

Output (rustc 1.100, x86-64; the default layout is not guaranteed). The fields take 13
bytes and the padding 3:

```
size=16 align=8
```

A `repr(C)` version of the same declaration would be 24 bytes: `u8` + 7 padding +
`u64` + `u32` + 4 padding. Show this contrast when explaining layout — it makes the
reordering concrete.

## Allocation cost model

| Operation | What it does | Notes |
| --- | --- | --- |
| `malloc`/`free` pair, allocator fast path | Allocator-dependent | The path most benchmarks measure |
| Same, allocator slow path | Allocator-dependent; may take a lock or ask the OS for memory | Where allocation outliers come from |
| `Vec::push`, no growth | Capacity check + store | O(1) |
| `Vec` growth | New buffer, O(n) copy | Amortized O(1) per push is guaranteed, the growth strategy is not; eliminate with `with_capacity` |
| `Arc::clone` | One `Relaxed` atomic increment of a counter shared by every clone; the drop is an atomic decrement | No allocation. Many cores cloning the same `Arc` contend on that cache line |
| `Box<T>` deref | One pointer chase | The cache miss, when there is one, is the cost |

Figures that have a source. They rank the steps; they do not time the code under
review:

| Step | Figure | Source, hardware, year |
| --- | --- | --- |
| Load that hits the L1 data cache | 4 cycles at best on Skylake Client (32 KB L1D); 5 on Ice Lake Client (48 KB) | Intel 64 and IA-32 Architectures Optimization Reference Manual, 248966-051US (October 2026), tables 2-16 and 2-9 |
| Load served by L2 | 12 cycles on Skylake Client (256 KB); 13 on Ice Lake Client (512 KB) | Same tables |
| Load served by L3 | 44 cycles on Skylake Client | Table 2-16 |
| Load from main memory | 100 ns | Jeff Dean, "Numbers Everyone Should Know", LADIS 2009 keynote: an order of magnitude for 2009 server hardware, no machine named |
| `Arc::clone` or drop: the atomic count update, uncontended | `lock add`/`lock xadd` on memory: 18 clock cycles on Intel Skylake and Skylake-X, about 8 on AMD Zen 3 and Zen 4 | Agner Fog, "Instruction tables", edition of 2025-09-20 |
| Allocator fast path and slow path | No citable figure: it depends on the allocator, its version, the size class and the thread count | Measure, see below |

How to measure on the target:

- **Counts**: the counting allocator in the next section, or `dhat`. Counts are exact
  and do not depend on the machine.
- **Time per allocation**: a criterion benchmark of the allocation and the matching
  drop, with `std::hint::black_box` around the value so that the optimizer cannot
  remove the pair (`performance-tuning.md` has the template). Run it with the
  allocator the service uses, and again with as many threads as production runs.
- **Cache behaviour**: `perf stat -d` over the benchmark binary (L1 and last-level
  cache loads and misses), and `perf stat -e cache-misses,cache-references`.
- **The tail**: an allocator's slow path shows in a latency histogram of the hot
  operation (p99.9, p99.99, max), not in a mean. See `low-latency-and-tail.md`.

The rule that follows: on a latency path, the number of allocations per operation is a
design parameter you state, and the target is usually zero. Measure it, do not assume
it.

## Hidden allocations on a hot path

An allocation rarely looks like one. This program counts allocator calls (`alloc` and
`realloc`) for the forms that most often hide in a hot loop:

```rust
// edition 2024, stable (Rust 1.100)
use std::alloc::{GlobalAlloc, Layout, System};
use std::fmt::Write as _;
use std::hint::black_box;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

static ALLOCATOR_CALLS: AtomicUsize = AtomicUsize::new(0);

struct Counting;

// SAFETY: every method forwards its arguments unchanged to `System`, which upholds the
// `GlobalAlloc` contract; the counter does not touch the allocation.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATOR_CALLS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the caller upholds `alloc`'s contract for `layout`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` and `layout` come from a matching call to this allocator.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCATOR_CALLS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the caller upholds `realloc`'s contract for `ptr`, `layout` and `new_size`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Returns how many times `f` called the allocator (`alloc` or `realloc`).
fn allocator_calls(f: impl FnOnce()) -> usize {
    let before = ALLOCATOR_CALLS.load(Ordering::Relaxed);
    f();
    ALLOCATOR_CALLS.load(Ordering::Relaxed) - before
}

fn main() {
    let id = black_box(42_u64);
    let shared = Arc::new([0_u8; 64]);
    let source = vec![1_u32, 2, 3, 4];
    let mut reused = String::with_capacity(64);
    let callback: &dyn Fn(u64) -> u64 = &|x| x + 1;

    let rows: [(&str, usize); 12] = [
        (
            "Box::new(id)",
            allocator_calls(|| drop(black_box(Box::new(id)))),
        ),
        (
            "Vec::<u64>::new()",
            allocator_calls(|| drop(black_box(Vec::<u64>::new()))),
        ),
        (
            "Vec::new() + 1000 pushes",
            allocator_calls(|| {
                let mut v = Vec::new();
                for i in 0..1000_u32 {
                    v.push(black_box(i));
                }
                black_box(&v);
            }),
        ),
        (
            "Vec::with_capacity(1000) + 1000 pushes",
            allocator_calls(|| {
                let mut v = Vec::with_capacity(1000);
                for i in 0..1000_u32 {
                    v.push(black_box(i));
                }
                black_box(&v);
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
            "write! into a reused String",
            allocator_calls(|| {
                reused.clear();
                write!(reused, "id={id}").expect("writing to a String cannot fail");
                black_box(&reused);
            }),
        ),
        (
            "source.clone()",
            allocator_calls(|| drop(black_box(source.clone()))),
        ),
        (
            "source.iter().map(..).collect::<Vec<_>>()",
            allocator_calls(|| {
                drop(black_box(source.iter().map(|x| x + 1).collect::<Vec<_>>()));
            }),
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
            "call through &dyn Fn",
            allocator_calls(|| {
                black_box(callback(id));
            }),
        ),
    ];
    for (what, calls) in rows {
        println!("{calls:>2}  {what}");
    }
}
```

Output (Rust 1.100.1, x86-64 Linux, the same in debug and release builds; run under
Miri with Stacked and Tree Borrows without a finding):

```
 1  Box::new(id)
 0  Vec::<u64>::new()
 9  Vec::new() + 1000 pushes
 1  Vec::with_capacity(1000) + 1000 pushes
 1  format!("id={id}")
 1  id.to_string()
 0  write! into a reused String
 1  source.clone()
 1  source.iter().map(..).collect::<Vec<_>>()
 1  Arc::new([0u8; 64])
 0  Arc::clone(&shared)
 0  call through &dyn Fn
```

The 9 is 1 `alloc` and 8 `realloc` calls; std does not guarantee the growth strategy,
so the number can change between versions.

| Form | Allocates | On a hot path |
| --- | --- | --- |
| `Box::new`, `Arc::new`, `Rc::new` | Once per call (a `Box` of a zero-sized value does not) | Keep the value inline, or take it from an arena, a slab or a pool filled at start-up |
| `Vec::new()`, `String::new()` | No: std documents that the vector does not allocate until elements are pushed | Free to construct; the cost comes with the first push |
| `push` or `push_str` past the capacity | A reallocation and a copy | `with_capacity` or `reserve` from a measured size, outside the loop |
| `format!`, `to_string()`, `to_owned()`, `String::from` | A new `String` per call | `write!` into a buffer that is cleared and reused |
| `clone()` of a `Vec`, `String` or `Box` | A new buffer per call | Borrow; or `a.clone_from(&b)`, which can reuse `a`'s buffer |
| `collect::<Vec<_>>()` | A new `Vec` per call | `out.clear(); out.extend(iter)` on a reused `Vec` (`clear` keeps the capacity) |
| `Arc::clone`, dropping an `Arc` | No allocation. An atomic increment or decrement on a count shared by every clone | Pass `&T`; clone once per task, not once per message; cores that clone the same `Arc` share its cache line |
| `Box<dyn Trait>`, `Box<dyn Fn>` | One allocation per box, plus the indirect call | A generic parameter, an enum, or `&dyn Trait` when the value already lives somewhere |
| A call through `dyn Trait` | No allocation | The cost is the indirect call and the inlining it prevents (`traits-and-type-system.md`) |

Clippy helps with some of these (Clippy 0.1.100): `unnecessary_to_owned`,
`box_collection`, `useless_vec`, `vec_init_then_push` and `slow_vector_initialization`
are in the `perf` group and warn by default; `format_push_string`,
`inefficient_to_string` and `format_collect` are in `pedantic`, and `redundant_clone`
and `needless_collect` in `nursery`, so they run only when the repo turns them on. No
lint proves a path allocation-free: the counting test does.

## Counting allocations

The program above is the dependency-free way. `dhat` adds the call sites:

```rust
// edition 2024, stable; Cargo.toml: dhat = "0.3"
// Not compiled for this page: dhat is not on the Rust Playground. Every name was checked
// against the dhat 0.3.3 documentation on docs.rs, and the program without the two dhat
// items compiles on Rust 1.100.
#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

fn main() {
    // Recording starts here. The report, dhat-heap.json, is written when this value drops.
    let _profiler = dhat::Profiler::new_heap();
    let mut v = Vec::new();
    for i in 0..1000 {
        v.push(i);
    }
    println!("len={}", v.len());
}
```

Run, then open `dhat-heap.json` in the DHAT viewer. `with_capacity(1000)` takes this
from 9 allocator calls to 1 — a difference a mean-latency benchmark can hide and a
tail-latency measurement shows. The dhat documentation says `dhat::Alloc` is slower
than the normal allocator and should only be enabled while profiling, so put it behind
a Cargo feature.

## Arena allocation

An arena is one large allocation carved up by bumping a pointer; deallocation is
freeing the whole region. It converts n allocations into 1, gives spatial locality
for free, and makes lifetimes trivially tied to the arena.

```
arena buffer (one 1 MiB mmap)
+--------------------------------------------------------------+
| node A | node B | node C | ......................... free ....|
+--------------------------------------------------------------+
                                    ^ bump pointer moves right only
reset() sets the pointer back to the start: all objects freed in O(1)
```

| Crate | Shape | Use |
| --- | --- | --- |
| `bumpalo` | Bump allocator, `&'arena T` references, `Drop` is not run for allocated values | Per-request scratch, parsers, ASTs |
| `typed-arena` | One type per arena, values are destroyed when the arena is, allows cyclic references via `&'a` | Graphs and trees built once |
| `slab` | Pre-allocated storage for one type; insertion returns a `usize` key | Connection tables, timer wheels |
| `slotmap` | Versioned keys; a stale key is detected, not misused | Entity systems, anything with removal |

The generational-index pattern in `slotmap` deserves a callout: it solves the
use-after-free that plain indices reintroduce. Each slot stores a version next to the
value and each key carries the version it was issued with; after a removal the
versions no longer match and the lookup returns `None`. This is the safe replacement
for pointer graphs in hot code.

Per-request arena in a server: allocate the arena once per connection, `reset()` at
the end of each request. `Bump::reset` keeps one chunk and returns any others to the
global allocator, so once that chunk is large enough for a request the steady state
makes no allocator calls, and the request's working set is contiguous.

## Global allocator choice

```rust
// Cargo.toml: mimalloc = "0.1"
// Not compiled for this page: mimalloc is not on the Rust Playground. The declaration is
// the one the mimalloc 0.1.52 documentation on docs.rs shows.
// Only the binary crate declares it: std allows one `#[global_allocator]` in the whole
// crate graph, so a library that set one would decide for every program that links it.
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;
```

| Allocator | What its documentation offers | Cost |
| --- | --- | --- |
| The platform allocator (`std::alloc::System`) | No dependency, nothing to build | Behaviour differs per platform |
| `mimalloc` | General-purpose allocator; optional `secure` mode | Extra dependency |
| `tikv-jemallocator` | jemalloc; opt-in features for statistics, profiling and background threads | Extra dependency; background threads need a cgroup CPU allowance |
| `snmalloc-rs` | Freeing on a different thread than the allocating one takes no lock | Extra dependency |

Which one gives the best latency or the smallest footprint depends on the workload;
none of the crates' documentation settles it. Benchmark the candidates under the
service's real allocation pattern before switching (`.claude/rules/rust/performance.md`).

In a container, the allocator's RSS behavior is what gets you OOM-killed, not peak
live bytes — see `kubernetes-and-deployment.md`.

Since Rust 1.100 a single `Vec` or `Box` can also use its own allocator: the
`std::alloc::Allocator` trait is stable, with `Vec::new_in`, `Vec::with_capacity_in`
and `Box::new_in` (release notes for 1.100.0, "Stabilize custom allocators"). Before
1.100 this needed nightly. It lets a hot path give one `Vec` an arena or a pool
without changing the allocator of the whole program. Not every collection followed:
`String` has no allocator parameter, and naming `VecDeque`, `HashMap` or `BTreeMap`
with one, `Rc::new_in`, `Arc::new_in` and the fallible `Box::try_new_in` and
`Vec::try_with_capacity_in` are still unstable in 1.100
(`.claude/skills/rust-memory-allocators/references/allocator-traits.md` has the full
list).

## Avoiding allocation

| Pattern | Replaces | Cost |
| --- | --- | --- |
| `SmallVec<[T; N]>` | `Vec<T>` for mostly-small collections | Inline storage up to N, spills to heap beyond |
| `ArrayVec<T, N>` | `Vec<T>` with a hard bound | Never allocates; past N, `try_push` returns an error and `push` panics |
| `Cow<'_, str>` | Always-owned `String` | Borrows until mutation forces a copy |
| `&mut String` / `&mut Vec<u8>` out-params | Returning owned buffers | Caller reuses one buffer forever |
| `Bytes` (from `bytes`) | `Vec<u8>` clones | Refcounted slices: cloning a `Bytes` copies no payload |
| `write!` into a reused buffer | `format!` | No allocation once the buffer's capacity covers the output |
| Object pool (`Vec` free list) | Per-op construction | Amortizes construction; watch for pool growth under bursts |
| Stack array + `&mut [u8]` | Heap scratch | No allocator call; bounded by stack size (spawned threads: 2 MiB by default on tier-1 platforms; the main thread's stack is set by the OS, not by Rust) |

`SmallVec` deserves the caveat: inline storage makes the struct larger, so a
`SmallVec<[u8; 64]>` in a struct you store a million of costs at least 64 MB of inline space.
Size the inline capacity from a histogram of real lengths, not intuition.

## Cache-conscious layout

Array-of-structs vs struct-of-arrays decides how many bytes of each cache line you
actually use:

```
AoS: iterating only `px` over 1M orders
+----+----+-----+------+----+----+-----+------+
| id | px | qty | side | id | px | qty | side |   64B line holds ~2.6 orders,
+----+----+-----+------+----+----+-----+------+   of which 8/24 bytes are wanted → 33% useful

SoA: prices contiguous
+----+----+----+----+----+----+----+----+
| px | px | px | px | px | px | px | px |         64B line holds 8 prices → 100% useful,
+----+----+----+----+----+----+----+----+         and a contiguous run the compiler can vectorize
```

Hot/cold splitting is the same idea within one entity: keep the fields touched every
iteration in one struct, move rarely-read metadata behind a `Box` or an index into a
side table. Verify the win with `perf stat -e cache-misses,cache-references`, not by
inspection.

## Alignment and false sharing

Two atomics in the same cache line make independent writers fight over the line via
the coherence protocol — throughput drops, and it looks like a mysterious
scaling failure. Fix with `#[repr(align(64))]` on a wrapper, or
`crossbeam_utils::CachePadded`, which aligns to 128 bytes on x86-64 and AArch64
(crossbeam-utils 0.8; its documentation explains that the prefetcher pulls 64-byte
lines in pairs):

```rust
use crossbeam_utils::CachePadded;
use std::sync::atomic::AtomicUsize;

pub struct Queue {
    // Written by the consumer only.
    pub head: CachePadded<AtomicUsize>,
    // Written by the producer only. Padded so that these writes do not invalidate the
    // cache line that holds `head`.
    pub tail: CachePadded<AtomicUsize>,
}
```

The padding has a price: each padded field takes at least 128 bytes there, so pad the
few fields that different threads write, not every field. Confirm the problem and the
fix with `perf c2c record` / `perf c2c report`, which lists the contended cache lines
and the accesses that hit them.

## Stack vs heap and stack overflow

The main thread's stack size is set by the operating system, not by Rust.
`std::thread::spawn` currently defaults to 2 MiB on all tier-1
platforms; change it with `Builder::stack_size` or the `RUST_MIN_STACK` environment
variable. Large futures are the modern cause of surprising stack pressure: an async
fn's state machine holds every local that is live across an `await` and contains the
futures it awaits, so sizes add up through nesting. `Box::pin` a large future to move
it to the heap, and check sizes with `size_of_val(&fut)` in a test.
