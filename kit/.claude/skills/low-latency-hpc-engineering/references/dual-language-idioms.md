# Dual-Language Idioms: C++ and Rust on the Hot Path

The same machine, two ways of talking to it. This file is the translation table plus the places
where the two languages genuinely differ in what the hardware ends up doing.

The C++ examples were compiled as C++17 on GCC 16.2 and Clang 23.1; the Rust examples on stable
Rust 1.100, edition 2024, unless a note says otherwise. Build flags belong to the repository: the
flag sets below are what to propose, not something to change as a side effect of another task.
Every library and crate named in the tables was checked on 2026-11-26 to exist under that name
with the stated role (its repository or its crates.io entry); a name here is a pointer to
evaluate, not an endorsement of a version.

## Contents

1. Build configuration
2. Where Rust is genuinely faster, and where it is not
3. Aliasing and bounds checks
4. Allocation control
5. Inlining, layout, and code generation
6. Error handling on a hot path
7. Concurrency primitives
8. Data structures for cache behaviour
9. FFI across the boundary
10. Undefined behaviour: the different shapes
11. Choosing a language for a new component

---

## 1. Build configuration

```bash
# C++ — baseline optimized, profilable (Clang; ThinLTO is a Clang feature)
clang++ -O3 -march=x86-64-v3 -fno-omit-frame-pointer -g \
    -flto=thin -fno-plt -DNDEBUG main.cpp -o app
# GCC: the same line with g++ and -flto in place of -flto=thin (GCC rejects -flto=thin)
# add: -fno-semantic-interposition (shared libs)
# never blanket: -ffast-math (see simd-and-vectorization.md §10)
```

```toml
# Rust — Cargo.toml
[profile.release]
opt-level        = 3
lto              = "fat"      # "thin" for build time; "fat" for the last few percent
codegen-units    = 1          # better optimization, slower builds
panic            = "abort"    # smaller, faster; loses unwinding (check your dependencies)
debug            = true       # keep symbols: profiles are useless without them
overflow-checks  = false      # default in release; enable in a separate "release-checked" profile

[profile.bench]
inherits = "release"
debug    = true
```

```bash
RUSTFLAGS="-C target-cpu=x86-64-v3 -C force-frame-pointers=yes" cargo build --release
```

`-march`/`target-cpu` guidance for both: use a **versioned baseline** (`x86-64-v2/v3/v4`) for
anything shipped, `native` only when the build and run machines are provably identical. See
`simd-and-vectorization.md` §7 for the dispatch alternative.

## 2. Where Rust is genuinely faster, and where it is not

Be precise here, because the folklore runs in both directions.

**Rust structurally ahead:**

- **No-alias information is checked.** `&mut [T]` guarantees exclusivity, so the optimizer gets
  the no-alias fact without the programmer promising anything the compiler cannot verify. In C++
  the same information requires `__restrict__`, a compiler extension that is an unchecked promise
  and a UB source. It matters in numeric loops, where possible aliasing blocks vectorization.
- **Move semantics with no leftover object.** A Rust move is a `memcpy` with no destructor call on
  the source; C++ moves leave a valid object that must still be destroyed.
- **Field order is the compiler's choice by default.** The default representation does not fix
  field order, so the compiler can reduce padding without the programmer noticing (see
  `memory-and-cache.md` §2).
- **Iterators optimize well** and eliminate bounds checks in the common patterns, without `unsafe`.

**C++ structurally ahead:**

- **Mature portable SIMD and GPU toolchains.** Highway, ISPC, CUDA/HIP/SYCL, Kokkos (and
  `std::simd` in the C++26 draft) - Rust's equivalents are younger, and `core::simd` is still
  nightly.
- **The numerical and HPC library ecosystem**: BLAS/LAPACK bindings, PETSc, Trilinos, Eigen,
  MPI bindings that are maintained by the same people who maintain the MPI implementations.
- **Compile-time computation and template specialization** for generating specialized kernels; Rust
  const generics are narrower.
- **Established codebase gravity**: interfacing with an existing HPC code is C++ by default.

**Neither, despite the claims:** raw arithmetic throughput, memory layout control, syscall cost,
atomics performance, or achievable latency. With Clang, both languages go through the same LLVM
optimizer and code generator. A benchmark showing a large difference is usually comparing an
idiomatic-but-different algorithm, a different allocator, or bounds checks that were not elided -
find out which before drawing a conclusion.

## 3. Aliasing and bounds checks

```cpp
// C++ with the GCC/Clang extension __restrict__ (MSVC spells it __restrict).
// The promise is unchecked: if a and b overlap, the behaviour is undefined.
#include <cstddef>
void axpy(float* __restrict__ a, const float* __restrict__ b, float k, std::size_t count) {
    for (std::size_t i = 0; i < count; ++i) {
        a[i] += k * b[i];
    }
}
```

```rust
// Rust: the guarantee is enforced by the type system; no annotation needed.
pub fn axpy(a: &mut [f32], b: &[f32], k: f32) {
    for (x, y) in a.iter_mut().zip(b) { *x += k * y; }  // no index, so no bounds check
}
```

Bounds-check elimination in Rust, in order of preference:

```rust
pub fn bump_all(data: &mut [f64], n: usize) {
    // 1. Iterators: the compiler knows the range; no checks emitted
    for x in data.iter_mut() { *x += 1.0; }

    // 2. Slice up front: one check (this line panics if n > data.len()) instead of n
    let s = &mut data[..n];
    for i in 0..n { s[i] += 1.0; }

    // 3. chunks_exact: every chunk has exactly 8 elements
    for c in data.chunks_exact_mut(8) { c[7] += c[0]; }

    // 4. get_unchecked: last resort, with a SAFETY comment naming the invariant
    for i in 0..n.min(data.len()) {
        // SAFETY: `i < data.len()` because the loop bound is `n.min(data.len())`.
        unsafe { *data.get_unchecked_mut(i) += 1.0; }
    }
}
```

Whether the optimizer removes the remaining checks in forms 2 and 3 is not guaranteed by the
language. Check the result rather than assuming: `cargo asm`, or count instructions with
`perf stat -e instructions` before and after. Bounds checks that the compiler removed cost nothing;
`unsafe` that removes nothing costs review time and risk.

## 4. Allocation control

```cpp
// C++17: PMR arena for a request-scoped lifetime
#include <cstddef>
#include <cstdint>
#include <memory_resource>
#include <vector>

struct Order {
    std::uint64_t id{0};
    double price{0.0};
};

[[nodiscard]] std::size_t handle_request(std::size_t expected) {
    static std::byte buffer[1 << 20];            // one request at a time uses this buffer
    std::pmr::monotonic_buffer_resource arena{buffer, sizeof buffer};
    std::pmr::vector<Order> orders{&arena};      // allocations bump a pointer; deallocation is a no-op
    orders.reserve(expected);                    // reserve to avoid growth reallocation
    for (std::size_t i = 0; i < expected; ++i) {
        orders.push_back(Order{i, 1.0});
    }
    return orders.size();
}                                                // the arena releases everything at once here

// Global allocator swap: link-time, no code change
// -ltcmalloc | -ljemalloc | -lmimalloc
```

`monotonic_buffer_resource` falls back to its upstream resource (by default `new`) when the buffer
is exhausted; pass `std::pmr::null_memory_resource()` as upstream to make that a `std::bad_alloc`
instead of a hidden heap allocation.

```rust
// Rust: global allocator (needs the `mimalloc` crate)
#[global_allocator]
static A: mimalloc::MiMalloc = mimalloc::MiMalloc;

pub struct Order { pub id: u64, pub price: f64 }

pub fn allocation(expected: usize) {
    // Arena (bumpalo; `bumpalo::collections` needs the crate's `collections` feature)
    let bump = bumpalo::Bump::new();
    let mut orders = bumpalo::collections::Vec::<Order>::new_in(&bump);
    orders.push(Order { id: 1, price: 1.0 });

    // Reserve
    let mut v: Vec<Order> = Vec::with_capacity(expected);
    v.push(Order { id: 2, price: 2.0 });

    // SmallVec / ArrayVec: inline storage, no heap traffic below the inline capacity
    let mut s: smallvec::SmallVec<[u32; 16]> = smallvec::SmallVec::new();
    s.push(7);
}
```

Compile status of this Rust block: the `Vec::with_capacity`, `SmallVec` and `Bump::new` lines were
compiled on the Rust Playground; the `mimalloc` lines and `bumpalo::collections` could not be (the
Playground has no `mimalloc` and builds `bumpalo` without the `collections` feature).

The hot-path target in both languages is identical: **zero allocations per operation**, verified by
counting (`heaptrack`, `dhat`, or a counting allocator shim in a test build), not by inspection.

## 5. Inlining, layout, and code generation

| Intent | C++ | Rust |
|---|---|---|
| Force inline | `__attribute__((always_inline))` | `#[inline(always)]` |
| Prevent inline (keep the hot path small) | `__attribute__((noinline))` | `#[inline(never)]` |
| Cross-crate/TU inlining | LTO | `#[inline]` + LTO |
| Cold path out of the way | `__builtin_expect`, `[[unlikely]]` (C++20), `__attribute__((cold))` | `#[cold]` and `#[inline(never)]` on the error-path function, `std::hint::cold_path()` |
| Branch hints | `[[likely]]`/`[[unlikely]]` (C++20) | `std::hint::cold_path()` in the unlikely branch (stable); `std::hint::select_unpredictable` for a value chosen by a condition the predictor will get wrong (stable); `std::hint::likely`/`unlikely` are nightly-only |
| Prevent optimization in a benchmark | `benchmark::DoNotOptimize` | `std::hint::black_box` |
| Alignment | `alignas(64)` | `#[repr(align(64))]` |
| Layout stability for FFI/serialization | declaration order of a standard-layout `struct`, `#pragma pack` | `#[repr(C)]`, `#[repr(packed)]` (taking a reference to a packed field is not allowed: copy the value or use `read_unaligned`) |

The highest-value structural pattern in both languages: **keep the hot path small and the cold path
out of line**. A hot loop that fits in the µop cache and whose error handling lives in a `#[cold]`
/`noinline` function leaves the front end less to fetch and decode. Whether that is measurable
depends on the loop: measure it.

## 6. Error handling on a hot path

```
C++ exceptions:  with table-based unwinding, no instructions on the path that does not throw;
                 a throw is expensive (stack unwinding, matching the handler by type): measure.
                 Never use exceptions for control flow on a hot path.
                 -fno-exceptions (GCC, Clang) removes the option entirely, and library
                 functions that would throw then abort.

Rust Result:     a branch and a discriminant. Cheap, but it IS a branch — and a `?` in a hot loop
                 creates one per call. Hoist the check out of the loop where possible.
Rust panic:      unwinding by default; `panic = "abort"` makes it a process abort.
                 A panic in a hot loop that "never happens" still costs the bounds check that
                 detects it — which is why bounds-check elimination matters (§3).
```

Both languages converge on the same discipline: **validate at the boundary, then run a hot loop that
cannot fail.** Parse and check the input once, construct a type that encodes the invariant
(`NonZeroUsize`, a validated wrapper, a slice of known length), and let the inner loop be
branch-free with respect to errors.

## 7. Concurrency primitives

| Concept | C++ | Rust |
|---|---|---|
| Thread | `std::jthread` (C++20) | `std::thread`, `std::thread::scope` |
| Atomic | `std::atomic<T>` | `core::sync::atomic::Atomic*` |
| Ordering | `std::memory_order_*` | `Ordering::*` (same model) |
| Mutex | `std::mutex`, `absl::Mutex`, `folly::MicroLock` | `std::sync::Mutex`, `parking_lot::Mutex` |
| RW lock | `std::shared_mutex` | `RwLock`, `parking_lot::RwLock` |
| Spin hint | `_mm_pause()` / `__builtin_ia32_pause()` | `core::hint::spin_loop()` |
| Thread-local | `thread_local` | `thread_local!`, or per-core arrays indexed by CPU id |
| Data parallel | OpenMP, TBB, C++17 parallel algorithms (`std::execution::par_unseq`) | `rayon` |
| Queues and channels | `folly::MPMCQueue`, `folly::ProducerConsumerQueue` (SPSC), `boost::lockfree::spsc_queue`, `rigtorp::SPSCQueue`, `moodycamel::ConcurrentQueue` | `crossbeam-channel`, `flume`, `std::sync::mpsc`; `rtrb` and `ringbuf` for SPSC rings |
| Safe memory reclamation | Folly hazard pointers, `liburcu` (`<hazard_pointer>` and `<rcu>` are C++26 draft and not shipped by any standard library as of 2026-11) | `crossbeam-epoch`, `haphazard` |
| Race checking | TSan, Relacy | loom, Miri, TSan |

Rust's `Send`/`Sync` are the material difference: they make "this type may cross a thread boundary"
a compile-time property rather than a code-review property. That does not prevent deadlocks, races
through atomics with wrong orderings, or logical races - state that when someone claims Rust
eliminates concurrency bugs.

## 8. Data structures for cache behaviour

| Need | C++ | Rust |
|---|---|---|
| Contiguous sequence | `std::vector`, `std::array` | `Vec`, `[T; N]`, `Box<[T]>` |
| Open-addressing hash map | `absl::flat_hash_map`, `boost::unordered_flat_map`, `ankerl::unordered_dense` (elements stored in the table itself, so no pointer stability) | `std::collections::HashMap` (a port of Google's SwissTable, the `hashbrown` crate), with `ahash`/`rustc-hash` as the hasher when resistance to hash flooding is not needed |
| **Question on a hot path** | `std::unordered_map` (one node per element in the mainstream implementations: rehashing must not invalidate pointers or references to elements, [unord.req.general]) | the default hasher (SipHash 1-3 as of Rust 1.100, documented as subject to change) when resistance to hash flooding is not needed |
| Small-size optimization | `absl::InlinedVector`, `boost::container::small_vector` | `smallvec`, `arrayvec`, `tinyvec` |
| Intrusive containers | `boost::intrusive` | `intrusive-collections`, or index-based designs |
| Ordered map | `absl::btree_map` (B-tree, cache-friendly) | `std::collections::BTreeMap` (already a B-tree) |
| Bitset | `std::bitset`, `boost::dynamic_bitset` | `bitvec`, `fixedbitset` |
| Arena-indexed graph | vectors + integer indices | `slotmap`, `slab`, or `Vec` + `u32` indices |

The universal advice in both languages: **prefer flat, index-based structures to pointer-based
ones.** Indices are smaller than pointers (`u32` vs 8 bytes), relocatable, serializable, and they
sidestep both the memory-reclamation problem in lock-free code and the borrow checker in Rust.

## 9. FFI across the boundary

```rust
// Rust calling C++ through a C ABI shim (or use the `cxx` crate for a checked bridge)
#[link(name = "kernels")]
unsafe extern "C" {
    fn kernel_axpy(a: *mut f32, b: *const f32, k: f32, n: usize);
}

pub fn axpy(a: &mut [f32], b: &[f32], k: f32) {
    assert_eq!(a.len(), b.len());
    // SAFETY: both pointers are valid for `a.len()` elements and properly aligned; `a` is
    // exclusively borrowed, so the two ranges cannot overlap; the callee does not keep them.
    unsafe { kernel_axpy(a.as_mut_ptr(), b.as_ptr(), k, a.len()) };
}
```

Costs and rules:

- **The call itself is cheap** (a normal call; no marshalling) *if* the types are `#[repr(C)]` and no
  conversion happens. Passing a `&str` to C requires a NUL-terminated copy - that is the expensive
  part, not the call.
- **Do not unwind across an `extern "C"` boundary.** A Rust panic that reaches one aborts the
  process. A C++ exception that enters Rust through one is undefined behaviour. Only
  `extern "C-unwind"` permits unwinding to cross, and even then `catch_unwind` on a C++ exception
  either aborts the process or returns an opaque `Err`, and which one is unspecified; the Rust
  reference gives no guarantee at all when C++ code catches, disposes of or rethrows a Rust panic
  (a panic must end the process or be caught by the Rust runtime that raised it). The robust
  design: catch on each side (`catch_unwind` in Rust, `noexcept` plus `try`/`catch` in the C++
  shim) and return an error code.
- **Ownership must be explicit**: which side allocates, which side frees, and with which allocator.
  Mixing `new`/`free` or Rust's allocator with `malloc` is a corruption bug that appears under load.
- `cxx`, `autocxx`, and `bindgen` reduce the hand-written surface; `cbindgen` generates C headers
  from Rust. For hot paths, keep the boundary coarse: one call per batch, not per element.

## 10. Undefined behaviour: the different shapes

Both languages have UB; they differ in where it lives and how it is found.

| Category | C++ | Rust |
|---|---|---|
| Out-of-bounds | anywhere, silent | only in `unsafe`; safe code panics |
| Use-after-free | anywhere | only in `unsafe` (or via raw pointers/FFI) |
| Data race | anywhere | only in `unsafe`; `Send`/`Sync` prevent the common cases |
| Signed overflow | UB | never UB: panics when overflow checks are on (the debug default), wraps when they are off (the release default) |
| Strict aliasing / type punning | UB unless `memcpy`/`std::bit_cast` | `transmute` rules; use `from_ne_bytes`/`bytemuck` |
| Uninitialized reads | UB through C++23; erroneous behaviour for automatic variables in the C++26 draft | `MaybeUninit` discipline required in `unsafe` |
| Detection tools | ASan, UBSan, TSan, MSan, Valgrind | Miri, plus the same sanitizers via `-Zsanitizer` |

The sanitizer matrix belongs in CI for both languages:

```bash
# C++
-fsanitize=address,undefined      # ASan + UBSan (cannot combine with TSan)
-fsanitize=thread                 # separate build
-fsanitize=memory                 # MSan; Clang only, needs an instrumented standard library

# Rust
cargo +nightly miri test
RUSTFLAGS="-Zsanitizer=address" cargo +nightly test --target x86_64-unknown-linux-gnu
RUSTFLAGS="--cfg loom" cargo test --release       # for lock-free code
```

## 11. Choosing a language for a new component

State the reasoning, not a preference:

```
Choose C++ when:
  - it must integrate with an existing C++ HPC/quant/engine codebase
  - it needs GPU kernels, ISPC, or the mature portable-SIMD ecosystem today
  - the team's depth is C++ and the schedule does not allow learning-curve risk
  - a vendor library (MPI, CUDA, BLAS, exchange APIs) has a C++-first interface

Choose Rust when:
  - concurrency correctness is a primary risk (lock-free structures, many threads, long-lived services)
  - the component is new, self-contained, and has a narrow interface to the rest
  - memory-safety failures would be expensive (network-facing parsers, multi-tenant boundaries)
  - the team can absorb the ecosystem gaps in HPC libraries

Choose either, and say so, when:
  - the work is a numeric kernel with a clean interface — write it once, expose a C ABI,
    and let the surrounding system be whatever it already is.
```

The honest default for a mixed shop: **C++ where the ecosystem is, Rust at the boundaries and in new
concurrent infrastructure, a C ABI between them.** That is a design decision with a rationale, which
is what the question actually deserves.
