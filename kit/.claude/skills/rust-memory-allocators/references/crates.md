# Allocation crates: what each documents, when it fits, what it costs

Read this before adding an allocation crate or writing an allocator by hand. Versions, dates and
feature names were read from crates.io and docs.rs on 2026-11-26 and re-checked on 2026-12-07.
"Last release" is the date of the newest stable version; a crate with an old date and millions of recent downloads is stable,
not abandoned, but check its issue tracker before depending on new behaviour.

Adding a dependency is a decision for the repo's owner (`.claude/brainiac/BRAINIAC.md`): propose it
with the measurement that justifies it.

## Arenas and keyed storage

| Crate | Version, last release | What its documentation says it is | Use it when | Cost and limits |
|---|---|---|---|---|
| `bumpalo` | 3.20.4, 2026-11-13, MSRV 1.71.1 | A bump arena. A full chunk is followed by a new chunk from the global allocator. `Drop` is not run for allocated values, except through `bumpalo::boxed::Box`. `Bump` is `!Sync`. | Many short-lived values of mixed types that die together: per request, per parse, per frame | Growth allocates; `reset` keeps one chunk and returns the others. Its own `Vec`, `String` and `Box` need the features `collections` and `boxed`. It works with `allocator-api2` collections (feature `allocator-api2`), not with the standard `Vec<T, A>` on stable (`allocator-traits.md`) |
| `typed-arena` | 2.0.2, 2023-01-09 | An arena for values of one type. Values are destroyed together when the arena is; `into_vec` recovers them. All values share one lifetime, so cycles between them are safe | Graphs and trees built once and dropped as a whole, where destructors must run | One type per arena; a value is freed only with the arena; no release since 2023 |
| `slab` | 0.4.12, 2026-01-31 | Pre-allocated storage for one type; `insert` returns a `usize` key; "keys may be reused" | Connection tables and timer entries, where the owner removes the key everywhere at once | No stale-key detection: a reused key reaches the new value. Grows by reallocating when full; its documentation shows the capacity check to add |
| `slotmap` | 1.1.1, 2025-12-06, MSRV 1.58 | Storage with versioned keys: "once a key is removed, it stays removed". Secondary maps attach more data to the same keys | Anything with removal where a stale handle must be detected: orders, entities, graph nodes | A version check per access; at most 2^32 - 2 elements; the documentation notes that a slot's version can wrap after 2^31 deletions and insertions on the same slot |
| `sharded-slab` | 0.1.7, 2023-10-04 | A lock-free concurrent slab, and a `Pool` whose entries are cleared in place and keep their heap capacity | A slab that several threads insert into and remove from | More machinery than a single-threaded slab; measure before choosing it for one thread |

`slab` and `slotmap` are the maintained forms of the slab in `writing-allocators.md`; `bumpalo`
is the maintained form of the arena, with growth.

## Collections that avoid the heap

| Crate | Version, last release | What it is | Use it when | Cost and limits |
|---|---|---|---|---|
| `smallvec` | 1.16.6, 2026-11-18 (2.0 is at release candidate 2.0.0-rc.1) | `SmallVec<[T; N]>`: N elements inline, then the heap | Most instances are small, a few are large, and the size distribution is measured | The value is at least as large as its inline buffer, wherever it is stored and whenever it is moved. Each access has to find out whether the data is inline or on the heap |
| `arrayvec` | 0.7.9, 2026-11-28, MSRV 1.51 | `ArrayVec<T, N>` and `ArrayString<N>`: fixed capacity, contents inline, no heap | There is a hard bound and exceeding it is an error to handle | `push` panics when full; `try_push` returns the element in an error |
| `tinyvec` | 1.13.3, 2026-09-13 | The same two shapes as the crates above with no `unsafe` in the crate; elements must implement `Default` | The repo forbids `unsafe` in dependencies of this kind | The backing array is a real `[T; N]`, so unused slots hold `Default` values |
| `heapless` | 0.9.4, 2026-11-18, MSRV 1.88 | Fixed-capacity `Vec`, `String`, `Deque`, maps, queues and memory pools that never use an allocator; operations that can run out of capacity return `Result` | `no_std` targets, and hot paths that want a collection with no allocator behind it at all | Capacity is a type parameter; a large capacity makes a large value wherever it is stored |

## Byte buffers and pools

| Crate | Version, last release | What it is | Use it when | Cost and limits |
|---|---|---|---|---|
| `bytes` | 1.12.2, 2026-11-17, MSRV 1.57 | `Bytes`: a cheaply cloneable, sliceable view of shared memory (four `usize` fields; cloning goes through a vtable and, for shared storage, raises a reference count). `BytesMut`: the unique, growable form | Network buffers that are split into frames and handed to several tasks without copying | A small slice keeps the whole buffer alive. Clone and drop are atomic operations on shared storage. `BytesMut::reserve` reclaims the buffer only when every other handle is gone |
| `object-pool` | 0.6.0, 2024-08-18 | A thread-safe pool; `try_pull` returns `None` when it is empty; objects return on drop and are not reset | Reusing expensive objects across threads | The caller must clear each object. Low recent activity |
| `lockfree-object-pool` | 0.1.6, 2024-05-19 | Pools with a reset closure; lock-free and mutex-based variants | The same, with a reset hook | Low recent activity; its own benchmark table is its only performance evidence |
| `opool` | 0.2.0, 2025-12-16 | A pool over a bounded lock-free queue, with a thread-local variant; allocation, reset and validation come from a trait | The same, with control over reset and validation | Small user base (crates.io download counts) |

A buffer pool is thirty lines of safe code (`preallocation.md`). Prefer that to a small
dependency unless the pool has to be shared between threads.

The types above in one program:

```rust
use arrayvec::{ArrayString, ArrayVec};
use bumpalo::Bump;
use bytes::{BufMut, Bytes, BytesMut};
use slab::Slab;
use smallvec::SmallVec;
use std::fmt::Write as _;

fn main() {
    // bumpalo: a growable bump arena. `alloc` returns `&mut T`; `reset` frees everything.
    let mut bump = Bump::with_capacity(4096);
    {
        let symbol: &str = bump.alloc_str("EURUSD");
        let levels: &mut [u32] = bump.alloc_slice_copy(&[10, 20, 30]);
        levels[0] += 1;
        assert_eq!((symbol, levels.iter().sum::<u32>()), ("EURUSD", 61));
    }
    let before_reset = bump.allocated_bytes();
    bump.reset(); // needs `&mut`: nothing may still borrow the arena
    assert_eq!(bump.allocated_bytes(), before_reset); // the chunk is kept for reuse

    // slab: slots of one type; `insert` returns a `usize` key that is reused after removal.
    let mut sessions: Slab<&str> = Slab::with_capacity(64);
    let first = sessions.insert("alice");
    assert_eq!(sessions.remove(first), "alice");
    let second = sessions.insert("bob");
    assert_eq!(first, second); // the same key now names another value: no generation check
    assert!(sessions.len() < sessions.capacity());

    // smallvec: inline up to N elements, then one heap allocation holds all of them.
    let mut fills: SmallVec<[u32; 4]> = SmallVec::new();
    fills.extend([1, 2, 3, 4]);
    assert!(!fills.spilled());
    fills.push(5);
    assert!(fills.spilled());

    // arrayvec: a hard bound and no heap at all. `try_push` reports a full vector.
    let mut top_of_book: ArrayVec<u64, 2> = ArrayVec::new();
    top_of_book.push(100);
    top_of_book.push(101);
    assert!(top_of_book.try_push(102).is_err());
    let mut label: ArrayString<16> = ArrayString::new();
    write!(label, "id={}", 42).expect("the text fits in 16 bytes");
    assert_eq!(label.as_str(), "id=42");

    // bytes: one allocation, shared by reference-counted views.
    let mut buffer = BytesMut::with_capacity(64);
    buffer.put_slice(b"HDR:");
    buffer.put_slice(b"payload");
    let mut frame: Bytes = buffer.freeze();
    let header = frame.split_to(4); // no copy: two views into one buffer
    let again = frame.clone(); // no copy: a reference count goes up
    assert_eq!(
        (&header[..], &frame[..], &again[..]),
        (&b"HDR:"[..], &b"payload"[..], &b"payload"[..])
    );
    assert_eq!(frame.as_ptr(), again.as_ptr());
}
```

Compiled with bumpalo 3.20.3, slab 0.4.12, smallvec 1.16.5, arrayvec 0.7.8 and bytes 1.12.1,
and again on 2026-12-07 with bumpalo 3.20.4, slab 0.4.12, smallvec 1.16.6, arrayvec 0.7.9 and
bytes 1.12.2, the versions on the Playground on each day. `typed-arena`, `slotmap`, `object-pool` and the global
allocators below are not on the Playground; their rows were checked against docs.rs only.

## Global allocators

Each is installed the same way, in the binary crate only:

```rust
// not compiled: none of these crates is on the Rust Playground. The declarations are the
// ones shown in the documentation of tikv-jemallocator 0.8.0 and mimalloc 0.1.52 on docs.rs.
// Cargo.toml: tikv-jemallocator = "0.8"   (or: mimalloc = "0.1")
#[cfg(not(target_env = "msvc"))]
#[global_allocator]
static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

// #[global_allocator]
// static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() {}
```

| Crate | Version, last release | What its documentation offers | Cost and limits |
|---|---|---|---|
| `std::alloc::System` | Part of std | "Based on `malloc` on Unix platforms and `HeapAlloc` on Windows". With glibc it is tuned through `mallopt(3)` and the `MALLOC_*` environment variables that page lists | Nothing to build. Behaviour differs per platform and C library. The default global allocator is formally unspecified; a program that must have `System` declares it |
| `tikv-jemallocator` | 0.8.0, 2026-12-06, MSRV 1.72 (bundles jemalloc 5.4.0) | jemalloc, built from source by `tikv-jemalloc-sys`. Features: `stats`, `profiling`, `profiling_libunwind`, `background_threads`, `unprefixed_malloc_on_supported_platforms`, and since 0.8 `alloc_trait`, which implements the standard `Allocator` (Rust 1.100 or later). Run-time control and statistics through `tikv-jemalloc-ctl` | Builds jemalloc from C source. Its README marks x86-64 Linux as the tier-1 target among those its CI builds and tests, and guards every example with `cfg(not(target_env = "msvc"))`. Background purging threads are off unless enabled. 0.8 changes `tikv-jemalloc-ctl`: names built from raw input and raw string writes now need `unsafe` (changelog) |
| `mimalloc` | 0.1.52, 2026-05-22 | Microsoft's mimalloc, v3 by default (`v2` is a feature). The `secure` feature adds guard pages, randomised allocation and encrypted free lists | Needs a C compiler at build time. The README puts the cost of `secure` at "usually around 10%" by mimalloc's own benchmarks |
| `snmalloc-rs` | 0.7.6, 2026-10-02 | Microsoft's snmalloc, described as a research allocator: freeing on the allocating thread needs no synchronisation, and freeing on another thread takes no lock (the block is passed back by message) | Builds the snmalloc C++ library |
| `talc` | 5.2.0, 2026-12-02, MSRV 1.64 | A `no_std` allocator over memory regions the program hands it: `TalcLock` (behind a `lock_api` mutex) for a `#[global_allocator]`, `TalcCell` for single-threaded use; implements the `allocator-api2` trait | Its README says who it is for: embedded systems, kernels and WebAssembly, and it recommends jemalloc or mimalloc on hosted systems |

How to choose:

- **Start from the default and measure.** No allocator's documentation promises a latency or a
  footprint for your workload. Run the service's own benchmark and a soak test under each
  candidate, with the production thread count, and compare the latency distribution (p99.9,
  p99.99, maximum) and the resident set size over time, not the mean
  (`.claude/rules/rust/performance.md`).
- **What usually differs**: behaviour when many threads allocate at once, the cost of freeing on
  a thread other than the allocating one (a producer thread allocates, a consumer frees), how
  much freed memory is kept and for how long, and what statistics and profiling exist.
- **jemalloc is the one with production heap profiling** (`hidden-allocations.md`) and detailed
  statistics (`review-checklist.md`).
- **One per program.** `#[global_allocator]` may appear once in the crate graph. A library never
  sets it.
- **C and C++ code in the same process** keeps using the C library's `malloc` unless the
  allocator crate is built to override it (for jemalloc, the features
  `unprefixed_malloc_on_supported_platforms` and `override_allocator_on_supported_platforms`).
  Memory must be freed by the allocator that allocated it; see "FFI" in `review-checklist.md`.
- **The hot path should not care.** If the allocation test shows zero calls on the hot path,
  the global allocator matters only for start-up, the slow paths and memory footprint. Fix the
  call count first; change the allocator second.

## Memory mapping and layout crates

`memmap2`, `libc`, `rustix` and `nix` are covered in `os-memory.md`; `zerocopy`, `bytemuck` and
`rkyv` in `layout-and-zero-copy.md`.
