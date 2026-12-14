# Log: `rust-memory-allocators` skill (new)

Date: 2026-11-26. Scope: `kit/.claude/skills/rust-memory-allocators/` (`SKILL.md`, `NOTICE.md`
and eight files under `references/`). The skill is new; nothing was imported. It serves items 1
and 16 and Part IV section A of the maintainer's master guideline, Rust column.

## How the content was verified

- **Toolchain:** the Rust Playground (`https://play.rust-lang.org`), stable channel, rustc
  1.100.0 (2026-11-09), edition 2024, debug mode; Clippy 0.1.100 with its default lints; Miri on
  the Playground's nightly (rustc 1.102.0-nightly), default settings (Stacked Borrows).
- **Every `rust` block is a complete program** (or, for one block, a test file). After the files
  were written, a script extracted every block from the published files and sent each one again
  to `/execute`, `/clippy` and, when it contains `unsafe`, `/miri`. So the results below are for
  the published text, not for drafts.
- **Blocks that cannot be compiled on the Playground** start with `// not compiled` and say why.
  A block that must not compile starts with `// compile_fail: E0xxx`.
- **Facts** were checked on 2026-11-26 against pages fetched that day; the sources are listed per
  file below. Stabilisation versions come from the release notes
  (`doc.rust-lang.org/stable/releases.html`). Crate versions, dates, MSRV and feature names come
  from the crates.io API; crate behaviour from docs.rs for the version named.

## Results: 32 Rust blocks

| Result | Count |
|---|---|
| Built, run (exit status 0, no compiler warning in the program build) and clean under Clippy | 28 |
| Fails to compile with exactly the stated error (E0793) | 1 |
| Not compiled, stated in the block | 3 |

Miri, for the 28 compiled blocks:

| Miri result | Blocks |
|---|---|
| Clean | 12 blocks with `unsafe`: `allocator-traits.md` 2, 3, 4; `hidden-allocations.md` 1, 2, 3; `layout-and-zero-copy.md` 1; `preallocation.md` 3; `review-checklist.md` 3; `writing-allocators.md` 1, 2, 4 |
| Clean, with loop counts reduced for the Playground's time limit | The three blocks of `hidden-allocations.md` (1000 iterations reduced to 40; in the test file 100 to 3 and 64 orders to 4). The first attempt with full counts timed out |
| Reports leaks, which is what the text says it does | `review-checklist.md` 1 (`leaks.rs`): six `memory leaked` errors |
| Not runnable under Miri | `os-memory.md` 2 (`libc`: Miri accepts only `MAP_PRIVATE \| MAP_ANONYMOUS` for `mmap`; a copy reduced to plain `mmap`, the slice, pre-faulting and `munmap` ran clean); `os-memory.md` 3 (stops at `sched_getcpu`, unsupported); `review-checklist.md` 4 (reads `/proc` and calls `malloc_trim`) |
| No `unsafe` | The remaining 12 blocks (seven of them `#![forbid(unsafe_code)]`) |

Not compiled, and why:

| Block | Reason | Checked against |
|---|---|---|
| `hidden-allocations.md`, `dhat` set-up | `dhat` is not on the Playground | dhat 0.3.3 crate documentation |
| `crates.md`, `#[global_allocator]` declarations | `tikv-jemallocator` and `mimalloc` are not on the Playground | tikv-jemallocator 0.7.0 README, mimalloc 0.1.52 documentation |
| `layout-and-zero-copy.md`, rkyv | The Playground builds rkyv 0.8.18 without `alloc` and `bytecheck`, so `to_bytes` and `access` do not exist there (E0425 observed) | The examples in the rkyv 0.8.18 documentation for `to_bytes`, `access`, `deserialize` |

One block (`hidden-allocations.md` 3) is a `tests/` file. On the Playground it was built as a
library with tests; that also builds it without `cfg(test)`, which reports four `dead_code`
warnings for helpers only the tests use. Both tests pass. In a real `tests/` file that build
does not exist. For Clippy, the `#[test]` attributes were removed so that the bodies are linted.

Version differences between the Playground and crates.io on the day: bumpalo 3.20.3 (3.20.4),
smallvec 1.16.5 (1.16.6), bytes 1.12.1 (1.12.2), zerocopy 0.8.63 (0.8.66), allocator-api2 0.2.21
(0.2.22; 0.4.0 is the highest). The examples use only API present in both.

Extra compile checks that back statements in the text (not published as blocks):

- Twelve one-line programs for the "still unstable in 1.100" table of `allocator-traits.md`:
  `Box::try_new_in`, `Vec::try_with_capacity_in`, `VecDeque<_, System>`, `HashMap<_, _, _, System>`,
  `Rc::new_in`, `Arc::new_in`, `BTreeMap<_, _, System>`, `[T]::to_vec_in`,
  `Box::new_uninit_slice_in`, `Box::pin_in`, `use std::alloc::AllocatorClone`,
  `set_alloc_error_hook`. Each was rejected with E0658 naming the feature given in the table.
- A program using `Vec<T, A>` generically (`extend`, `push`, `sort_unstable`, `retain`,
  `into_boxed_slice`, `clone` with `&System`, `Box<dyn Debug, System>`): compiles and runs on
  stable 1.100.0.
- `Vec<u32, &bumpalo::Bump>` with the standard `Vec`: rejected, E0277.
- Three programs that misuse the stack allocator's API (returning a reference from a scope,
  storing an inner reference in an outer variable, allocating from the outer frame inside an
  inner scope): rejected ("lifetime may not live long enough", E0521, E0502).
- The arena example with `reset` in the same block as a live `Vec<_, &Arena>`: rejected, E0502.
- `Vec::with_capacity(16)` followed by `set_len(16)`: denied by Clippy (`uninit_vec`); Miri did
  not report the run. The text says both.

## Sources per file

**`references/hidden-allocations.md`**: std documentation for `Vec` ("Guarantees"), `String`,
`HashMap`, `Box` (module "Memory layout"), `Arc` ("Thread Safety"), `GlobalAlloc`, `System`,
`sync_channel`; `library/alloc/src/raw_vec/mod.rs` at tag 1.100.0 (growth: doubling, minimum
capacity 8, 4 or 1); hashbrown 0.17.2 `src/raw.rs` (`resize_inner` rehashes and copies every
entry); release notes 1.93 (thread-locals in a global allocator); dhat 0.3.3; Valgrind manual
(DHAT, Massif); heaptrack README; Bytehound README and the GitHub API (last release 0.11.0 on
2022-11-23, last push 2023-07-28, not archived, not on crates.io); `perf-probe(1)`,
`perf-stat(1)`, `perf-trace(1)`, `perf_event_open(2)`, and the software event names in the
kernel's `tools/perf/pmu-events/arch/common/common/software.json`; `mallopt(3)`; jemalloc manual
(5.4.0) and wiki ("Heap Profiling", "Leak Checking"); `tikv-jemalloc-sys` README (features,
`_RJEM_MALLOC_CONF`); jemalloc_pprof 0.9.0; async-trait 0.1.92; crossbeam-queue 0.3.14; the
Clippy 1.100 lint list for every lint and group named. The counts in the two output listings
are measurements from the Playground and are labelled as such.

**`references/allocator-traits.md`**: release notes 1.100.0 ("Stabilize custom allocators" and
the stabilised API list), 1.65, 1.57, 1.93, 1.44, 1.95; std documentation for `Allocator`,
`GlobalAlloc`, `Layout`, `handle_alloc_error`, `std::alloc` (module), `std::alloc::alloc`,
`System`, `Box` (module), `Vec`; the Reference, "The `global_allocator` attribute"; the
allocator-api2 README and crates.io (0.4.0 of 2025-12-11, 0.2.22 of 2026-11-26); hashbrown
0.17.2 feature list (depends on allocator-api2 ^0.2.9); bumpalo 3.20.4 documentation.

**`references/writing-allocators.md`**: the contracts above; `<ptr>::addr` (1.84); the Miri
README (what it detects, the flags named, leak checking); rustdoc book ("Documentation tests",
`compile_fail`).

**`references/crates.md`**: crates.io and docs.rs for bumpalo 3.20.4, typed-arena 2.0.2, slab
0.4.12, slotmap 1.1.1, sharded-slab 0.1.7, smallvec 1.16.6 (2.0.0-beta.5 exists), arrayvec
0.7.8, tinyvec 1.13.3, heapless 0.9.4, bytes 1.12.2, object-pool 0.6.0, lockfree-object-pool
0.1.6, opool 0.2.0, tikv-jemallocator 0.7.0, mimalloc 0.1.52, snmalloc-rs 0.7.6, talc 5.1.1
(and its repository README), `System`.

**`references/preallocation.md`**: std documentation for `Vec` (`with_capacity`, `reserve`,
`reserve_exact`, `clear`, `shrink_to_fit`, `into_boxed_slice`, `set_len`,
`spare_capacity_mut`, `clone_from`), `HashMap::with_capacity`, `MaybeUninit`, `Read::read` and
`read_buf`; release notes 1.60, 1.82, 1.92; smallvec 1.16.6 (`shrink_to_fit`); bytes 1.12.2
(`BytesMut::reserve`); Clippy lints `uninit_vec`, `uninit_assumed_init`,
`slow_vector_initialization`.

**`references/os-memory.md`**: `mmap(2)`, `madvise(2)`, `mlock(2)`, `mbind(2)`,
`set_mempolicy(2)`, `numa(7)`, `getrlimit(2)`, `numactl(8)`, `numastat(8)`, `systemd.exec(5)`
(man7.org); kernel documentation: "HugeTLB Pages", "Transparent Hugepage Support", "NUMA Memory
Policy", sysctl `kernel.numa_balancing`, ABI `sysfs-bus-pci` (`numa_node`); memmap2 0.9.12
(`MmapOptions`, `Advice`, `MmapMut`); rustix 1.1.6 (`rustix::mm`); nix 0.32.0 source
(`src/sys/mman.rs` at tag v0.32.0, because docs.rs has no built documentation for 0.32.0 or
0.31.4); libc 0.2.191 (functions and constants present or absent, by fetching each item's page);
hwlocality, hwloc2, libnuma-sys, core_affinity on crates.io; the perf event tables in the
kernel's `tools/perf/util/evsel.c` for the `dTLB-*` names.

**`references/layout-and-zero-copy.md`**: the Reference, "Type layout"; error code E0793;
`Option` ("Representation"); release notes 1.77, 1.80, 1.82, 1.100; zerocopy 0.8.66; bytemuck
1.25.2; rkyv 0.8.18; bytes 1.12.2; crossbeam-utils 0.8.23 (`CachePadded`); soa_derive and
soa-rs on crates.io.

**`references/review-checklist.md`**: std documentation for `Rc`, `Arc`, `Weak`, `mem::forget`,
`System`; tokio 1.54.1 (`JoinHandle`, `JoinSet`); `proc_pid_status(5)`, `proc_pid_smaps(5)`,
`mallinfo(3)`, `malloc_trim(3)`, `mallopt(3)`; jemalloc manual (`stats.*`, decay options);
tikv-jemalloc-ctl 0.7.0 (`stats`, `epoch`); Valgrind Memcheck manual; the rustc unstable book
("sanitizer"); kernel "Control Group v2" (`memory.max`, `memory.current`). The RSS listing is a
measurement from the Playground and is labelled as such.

## The master guideline: what was checked

| Line | Finding |
|---|---|
| "nightly Allocator trait" | Out of date. `std::alloc::Allocator` is stable since Rust 1.100.0 (2026-11-12), with `Vec::new_in`, `Vec::with_capacity_in`, `Box::new_in` and the raw-parts conversions. Still unstable: every other collection with an allocator, `Rc`/`Arc::new_in`, all `try_*_in` constructors, `AllocatorClone` (feature `allocator_ext`, issue 163177) |
| `bumpalo`, `typed-arena`, `slab`, `tikv-jemallocator`, `mimalloc`, `talc`, `memmap2` | All exist and are published; versions in `crates.md`. `typed-arena` has had no release since 2023. `talc` is aimed at `no_std` and WebAssembly and its own README recommends jemalloc or mimalloc on hosted systems |
| "pre-allocated Vec/Box pools" | Covered in `preallocation.md` and `writing-allocators.md` |
| `rkyv`, `zerocopy`, `bytemuck`, `bytes::Bytes`, `flatbuffers`, `capnp` | All exist; `rkyv` is at 0.8, `zerocopy` at 0.8, `bytemuck` at 1.25. `flatbuffers` and `capnp` are only named; they are not covered |
| "Bytehound", "dhat-rs", "Heaptrack", "jemalloc prof" (Part III) | Bytehound is unmaintained (see above). `dhat` documents itself as experimental with low-priority maintenance; last release 2024-02-04. heaptrack and jemalloc profiling are current |
| "k6" for soak tests (Part IV A) | Not covered: a load generator is outside this skill. The soak-test requirement itself is in `review-checklist.md` |

## Errors found in the inputs (not carried over)

### Skill pack (`low-level-dev-skills`)

| Where | Statement | Problem | Source |
|---|---|---|---|
| `rust-unsafe/references/unsafe-patterns.md`, "Stacked Borrows" | An example (`let raw = &mut x as *mut u32; let shared = &x; let _ = unsafe { *raw };`) labelled "VIOLATION" | Miri (default Stacked Borrows) accepts the program and prints the value. The stated rule is too strong | Run on the Playground's Miri |
| Same file, `AlignedBuffer::new` | "Safety: layout.size() > 0 (checked by from_size_align)" | `Layout::from_size_align` accepts size 0, so `alloc` can be called with a zero-sized layout, which is undefined behaviour | `Layout` and `GlobalAlloc::alloc` documentation |
| Same file | `ptr::copy`: "memcpy (may overlap for copy_nonoverlapping)" | Misleading as written: `copy_nonoverlapping` requires non-overlapping ranges; it is `copy` that allows overlap | `std::ptr` documentation |
| `rust-unsafe/SKILL.md`, transmute section | `slice::from_raw_parts(bytes.as_ptr() as *const f32, 1)` called "sound if types have same size/align" | A `&[u8]` is not aligned for `f32`, and the two types do not have the same size or alignment. Use `f32::from_le_bytes` or a checked cast | bytemuck documentation ("might fail if ... doesn't have alignment 4") |
| `custom-allocators/SKILL.md`, tracking allocator | Overrides only `alloc` and `dealloc` | Correct, but every `realloc` then goes through allocate, copy, free; the text does not say so | `GlobalAlloc` provided methods |
| Same file, "Rust allocator UB: wrong Layout in dealloc: store size/align with allocation" | Advice | The caller of `dealloc` already supplies the layout, by contract. Storing it in the block is for C-style `free(ptr)` interfaces | `GlobalAlloc::dealloc` documentation |
| Same file, `MIMALLOC_PAGE_RESET=1`, "generally lower metadata overhead than jemalloc" | Claims | Not verified; neither is used |  |
| `numa-programming/SKILL.md` | "Expect 1.5-3x slowdown for remote access" | No source. Replaced by the kernel's statement that remote access has a penalty, and a way to measure | Kernel sysctl documentation, `numa_balancing` |
| `cpu-cache-opt/SKILL.md` | Cache latencies ("L1 ~4 cycles", "L3 ~40 cycles") and thresholds ("> 5% is concerning; > 20% is severe") | No source, no hardware named. Not used; the kit's sourced figures are in `advanced-rust-engineering/references/memory-and-allocation.md` |  |
| Same file | `struct alignas(64) PaddedCounter { ...; char padding[60]; }` | The manual padding makes the struct 128 bytes; `alignas(64)` alone already rounds the size up to 64 | C++ alignment rules; the Rust equivalent is shown with `size_of` assertions |
| `rust-profiling/SKILL.md` | `heaptrack_print heaptrack.myapp.*.zst` and `valgrind --tool=dhat` listed without limits | Both see only the C library's `malloc`; a statically linked jemalloc or mimalloc is invisible to them. Added to the text | heaptrack README; `System` documentation |

### Books

| Book | Statement | Problem | Source |
|---|---|---|---|
| Programming_Rust (2018), "Building Vectors Element by Element" | When a vector outgrows its buffer "it chooses a new buffer twice as large", starting from capacity 1 | The growth strategy is explicitly not guaranteed. In 1.100 the first allocation holds 8, 4 or 1 elements depending on element size, then doubles | `Vec` "Guarantees"; `raw_vec/mod.rs` |
| Same, chapter on collections | After `reserve_exact(n)`, "vec.capacity() is exactly vec.len() + n" | The documentation promises only "greater than or equal" and says the capacity "can not be relied upon to be precisely minimal" | `Vec::reserve_exact` |
| Same | "Vec and the system's heap allocator may round up requests, even in the with_capacity case" | Half right today: `Vec` guarantees that `with_capacity(n)` requests exactly `n` elements; only the allocator may return more | `Vec` "Guarantees" |
| Same | Weak pointers are mentioned and left out | Not an error; the topic is covered here because cycles are the main safe leak |  |
| Effective_Rust (2024), "Fallible Allocation" | The `try_` variants return `Result<_, AllocError>` | `Vec::try_reserve` returns `Result<(), TryReserveError>`. `AllocError` is the error of the `Allocator` trait | `Vec::try_reserve` |
| Same | Infallible allocation can be disabled "by turning off the `no_global_oom_handling` config flag (which is on by default)" | Reversed: the infallible functions are compiled under `#[cfg(not(no_global_oom_handling))]`, so the flag is off by default and setting it removes them | `raw_vec/mod.rs` |
| Same | "`Box::try_new` is available (with the nightly toolchain)" | Still true in 1.100 |  |
| Rust_for_C++_Developer (2026), "Avoiding expensive initialization" | `Vec::with_capacity()` followed by `set_len()` gives "an entirely uninitialized buffer" that the program is "free to write into" | `set_len` requires the elements to be initialised already. Clippy denies the pattern (`uninit_vec`). The sound form is `spare_capacity_mut`, then `set_len` | `Vec::set_len` "Safety"; Clippy lint list |
| Same | "`with_capacity()` ... similar to `std::vector::reserve()`" | Fine as an analogy |  |
| Practical_System_Programming_for_Rust_Developers (2020), chapter 5 | "the operating system allocates memory on the stack" for each variable | Imprecise: local variables live in the function's stack frame, which compiled code sets up; nothing is requested from the operating system per variable. Not used | |
| Same | The stack and heap grow toward each other and "in the event that they meet, a stack overflow error occurs" | A simplified historical model. On Linux large allocations come from `mmap`, and thread stacks have fixed sizes | `mallopt(3)` (`M_MMAP_THRESHOLD`); not used |
| Same | "BSS segment contains uninitialized variables" | Rust has no uninitialised statics; zero-initialised ones are what goes there. Not used |  |
| Rust_Standard_Library (2018) | Collections chapter | Nothing found that contradicts current documentation in the passages read (capacity, `shrink_to_fit`, slab). The book predates most of what this skill covers and was not used further |  |

The passages read: Programming_Rust, the vector sections ("Arrays, Vectors, and Slices" and
the "Collections" chapter), the string capacity methods and the `Rc` section; Effective_Rust,
the smart-pointer material, "Who's Afraid of the Big Bad Copy?" and "Fallible Allocation";
Practical_System_Programming, chapter 5 ("Memory Management in Rust") and the standard-library
overview; Rust_for_C++_Developer, the vector section of chapter 5 and "Optimization in Rust"
(chapter 10); Rust_Standard_Library, the collections chapter.

## Consistency with existing kit content

`kit/.claude/skills/advanced-rust-engineering/references/memory-and-allocation.md` was read and
not edited. No contradiction was found: its statements on `Allocator` in 1.100, the nine
allocator calls for 1000 pushes, `CachePadded` at 128 bytes, the `repr` table and `dhat` agree
with this skill. This skill adds one caveat to its "Global allocator choice" table: the default
global allocator is formally unspecified by std.

## Left unconfirmed

None in the published text. Three things are stated as measurements, not guarantees, and are
labelled so in the text: the allocation counts for std and Tokio types, the default-layout size
of the example struct, and the RSS figures.

Not verified, and therefore not claimed anywhere: behaviour on Windows and macOS (only what
`memmap2` documents is repeated); any latency or throughput figure for any allocator; `nix`
through built documentation (its 0.32.0 source was read instead); `rustix::mm` and `nix` by
compilation.

## For the coordinator

- `THIRD-PARTY-NOTICES.md`: the skill pack (MIT, "Copyright (c) 2026 chessMan") and the five
  books are named in the skill's `NOTICE.md`. Nothing was copied, so no licence text is carried;
  add an entry there if the root file lists consulted sources.
- `README.md`, `CHANGELOG.md`, `docs/roadmap.md`, `braniac-rust.json`, `plugin.json`: list the
  new skill and bump the version.
- `advanced-rust-engineering/SKILL.md` could point to this skill from its row 3; not edited.
- `eng/check-kit.sh` passes with the skill in place; no exception is needed.
- `rules/performance.md` could mention the allocation-count test; a decision for the maintainer.

## Final revision (2026-12-07)

An independent second review of every file, as part of the kit's soundness core: every
`// SAFETY:` argument re-derived from the `GlobalAlloc`, `Allocator`, `Layout`, `ptr` and
`MaybeUninit` documentation and the Reference's list of undefined behaviour; every block with
`unsafe` run under Miri with Stacked Borrows and with Tree Borrows; every measured count
re-run.

### The main finding: the blocks were not rustfmt-clean

The first pass sent the blocks to `/execute`, `/clippy` and `/miri`, not to `/format`. 24 of
the 32 blocks differed from rustfmt's output (stable, edition 2024): they were written with
wider struct literals, argument lists and method chains than rustfmt's defaults allow. Each was
replaced by rustfmt's own output and every program was run again afterwards (results below).
Per file: `SKILL.md` 1, `allocator-traits.md` 2, `crates.md` 1, `hidden-allocations.md` 3,
`layout-and-zero-copy.md` 4 (the uncompiled rkyv block included), `os-memory.md` 3,
`preallocation.md` 3, `review-checklist.md` 3, `writing-allocators.md` 4. Formatting only; no
token changed.

### Other changes, with sources

| File | Was | Now | Source |
|---|---|---|---|
| `hidden-allocations.md`, the three counting allocators | `let _ = CALLS.try_with(..)`: one with no comment, two with a comment that said why `try_with` and not why the `Result` may be dropped | Each says that `try_with` fails only while the thread's locals are being destroyed, and that a call made then is not counted, which is why the result is ignored | `.claude/rules/error-handling.md` (`let _ =` on a `Result` needs the reason); std `LocalKey::try_with` |
| `crates.md`, global allocators | `tikv-jemallocator` 0.7.0 (2026-05-25); the not-compiled block said 0.7 | 0.8.0 (2026-12-06): MSRV 1.72, bundles jemalloc 5.4.0, new feature `alloc_trait` (implements the standard `Allocator`, Rust 1.100 or later); `tikv-jemalloc-ctl` 0.8 needs `unsafe` for names built from raw input and for raw string writes. The README still marks x86-64 Linux tier 1 among its CI targets and guards every example with `cfg(not(target_env = "msvc"))`; the block now says `"0.8"` | crates.io API; tikv-jemallocator `CHANGELOG.md` (0.8.0), `jemallocator/README.md`, `jemalloc-sys/README.md` (features, `_RJEM_MALLOC_CONF`, `profiling_libunwind` livelock note), docs.rs 0.8.0 |
| `hidden-allocations.md` | "jemalloc heap profiling through `tikv-jemallocator` 0.7" | 0.8; the steps (`profiling` feature, `_RJEM_MALLOC_CONF`, `prof.dump`, `jeprof --base`) hold for 0.8 | Same sources; docs.rs `tikv-jemalloc-ctl` 0.8.0 (`raw`, `epoch`, `stats`) |
| `crates.md` | `talc` 5.1.1 (2026-09-09); `arrayvec` 0.7.8 (2026-07-02); smallvec "2.0 is in beta" | `talc` 5.2.0 (2026-12-02; `TalcLock`, `TalcCell` and the `allocator-api2` support unchanged, README still recommends jemalloc or mimalloc on hosted systems); `arrayvec` 0.7.9 (2026-11-28); smallvec 2.0.0-rc.1 | crates.io API; docs.rs talc 5.2.0; talc README |
| `crates.md`, `allocator-traits.md` | "Compiled with" the Playground versions of 2026-11-26 | Also the versions of the re-run (bumpalo 3.20.4, smallvec 1.16.6, arrayvec 0.7.9, bytes 1.12.2, allocator-api2 0.2.22) | Playground `/meta/crates` |
| `review-checklist.md`, RSS listing | A run on 1.100.0; text: "the RSS is still 55 MiB" | The 2026-12-07 run on 1.100.1 (live heap identical, resident sizes 68 KiB lower); "about 54 MiB (55 220 KiB)": 55 288 KiB, the old figure, was 54.0 MiB, not 55 | Playground runs; arithmetic |
| `hidden-allocations.md`, both output listings | Rust 1.100.0 | Same counts on 1.100.1, in debug and in release (27 rows; 5 Tokio rows with tokio 1.54.1) | Playground runs, debug and release |
| `os-memory.md` | Reduced `libc` copy run under Miri's default model | Run with both models, clean | Miri run |
| `hidden-allocations.md` | Bytehound "Status on 2026-11-26" | Unchanged on 2026-12-07 (last push 2023-07-28, not archived) | GitHub API |
| All files | First-pass dates, 1.100.0, Miri default model | Re-check date, 1.100.1, rustfmt, both models | This revision |

### Re-verified and found correct (bulk)

- **Soundness of every `unsafe` block and impl.** `Arena`: the bump arithmetic is checked and
  cannot unwind; `alloc` hands out disjoint ranges tied to `&self`; `reset` and drop need
  `&mut self`; as an `Allocator`, blocks are invalidated only in the ways the trait allows (the
  lifetime of `&'a Arena` ends, or `&mut` access); `grow` extends in place only the most
  recent block and only when the new alignment holds; `deallocate` gives back only the most
  recent block. `Pool`: a slot is initialised exactly while its handle exists; a `T::drop`
  that panics leaks one slot and breaks nothing; a `T::drop` that re-enters the pool sees a
  consistent free list. `Stack`: the higher-ranked closure lifetimes and `&mut` on
  `Frame::scope` give the three rejections listed below; `Rewind` restores the top on panic.
  The `GlobalAlloc` wrappers forward every call unchanged, never unwind and account `realloc`
  in both directions. `Budget` reports exact sizes so the caller's layout always fits the
  block. `CBuffer` frees with `free` what `calloc` returned, once. The uninitialised-memory
  helpers raise `len` only over written elements.
- **The must-not-compile claims**, compiled again on 1.100.1: returning an allocation out of
  `Stack::scope` ("lifetime may not live long enough"); storing an inner allocation in an
  outer variable (E0521); allocating from the outer frame inside a nested scope (E0502);
  `arena.reset()` while an `Order` with a `Vec<u32, &Arena>` is alive (E0502); the packed
  field reference (E0793). `Box::try_new_in` and `Rc::new_in` still E0658 (`allocator_ext`)
  while `Vec::new_in(System)` compiles.
- **std documentation**: `Allocator` (the inline-memory warning, zero-sized requests,
  equivalence, currently allocated and invalidated blocks, memory fitting); `GlobalAlloc`
  (unwinding is undefined behaviour; the re-entrance list `thread_local`, `thread::current`,
  `park`/`unpark`; whether allocations happen is not part of program behaviour); `Layout`;
  `Option` representation (null-pointer optimisation list).
- **Since-versions** from the release notes: `Allocator` and the `Vec`/`Box` constructors 1.100;
  `Layout::repeat` and `dangling_ptr` 1.95; `Vec::into_raw_parts` 1.93; `spare_capacity_mut`
  1.60; `Box::new_uninit_slice` 1.82; `Box::new_zeroed_slice` 1.92; `offset_of!` 1.77, nested
  1.82; `size_of`/`align_of` in the prelude 1.80; field reordering allowed in
  `repr(packed(1))` 1.80; `aligned_fields_in_packed` 1.100.
- **Clippy groups** of every lint named (list of 1.100): the `perf` lints of the table, the
  `pedantic` and `nursery` ones, `uninit_vec` and `uninit_assumed_init` (correctness),
  `mem_forget` (restriction).
- **Measured outputs**, all reproduced on 1.100.1: the 27 allocation counts (debug and
  release), the 5 Tokio counts, `reserve` 1280 against `reserve_exact` 1000, the `SmallVec`
  sizes (24/32/272/24/16), `default: size 16 align 8` and `hot 16 bytes, cold 56 bytes`, the
  AoS/SoA byte counts, the `mlockall` refusal (`os error 12`), Miri's six leak reports.
- **Crates on 2026-12-07**: every version in the skill re-read from the crates.io API;
  changed ones are listed above. nix 0.32.0 and 0.31.4 still have no documentation build on
  docs.rs.

### What was run (Rust Playground, 2026-12-07)

Stable 1.100.1, edition 2024; rustfmt; Clippy 0.1.100; Miri on nightly 1.102 with
`aliasingModel` `stacked` and `tree`.

| Result | Blocks |
|---|---|
| rustfmt unchanged (after the reformatting above) | All 32 |
| Built, run, Clippy clean | 27 programs |
| `tests/` file: built with tests (debug and release, 2 passed), Clippy clean with the `#[test]` attributes removed, four `dead_code` warnings in the non-test build as the text says | `hidden-allocations.md` 3 |
| Fails with exactly the stated error | `layout-and-zero-copy.md` 2 (E0793) |
| Miri clean, both models | `allocator-traits.md` 2, 3, 4; `hidden-allocations.md` 1, 2 (loops /10), 3 (100 to 3, 64 to 4); `layout-and-zero-copy.md` 1, 4; `preallocation.md` 3; `review-checklist.md` 3; `writing-allocators.md` 1, 2, 4; the reduced copy of `os-memory.md` 2 |
| Miri reports the six leaks the text describes, both models | `review-checklist.md` 1 |
| Not runnable under Miri, as stated | `os-memory.md` 2 (`mmap` flags), 3 (`sched_getcpu`); `review-checklist.md` 4 (`malloc_trim`) |
| Not compiled, as stated | `crates.md` 2, `hidden-allocations.md` 4, `layout-and-zero-copy.md` 6 (rustfmt-checked) |

### For the coordinator

- Other skills name `tikv-jemallocator` without a version (`advanced-rust-engineering`,
  `rust-debugging-profiling-observability`); their statements (features, `_RJEM_` prefix)
  hold for 0.8.0. The first-pass log of `advanced-rust-engineering` part 1 lists
  "tikv-jemallocator 0.7.0" as current on 2026-11-26; 0.8.0 appeared on 2026-12-06.
