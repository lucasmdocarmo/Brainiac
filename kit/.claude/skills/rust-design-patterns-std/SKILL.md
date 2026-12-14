---
name: rust-design-patterns-std
description: The Rust standard library and design patterns at depth, for latency-critical code - collections with their documented complexity, memory layout and measured allocation behaviour (Vec, VecDeque, HashMap as a SwissTable port with SipHash 1-3 and when to change the hasher, HashMap churn and capacity, BTreeMap nodes, BinaryHeap, LinkedList), iterators (laziness, size_hint, ExactSizeIterator, FusedIterator, TrustedLen, what collect and extend allocate, in-place collect), strings and paths (str, String, OsStr, Path, CStr, Cow, char boundaries, path joining and traversal), smart pointers and interior mutability (Box, Rc, Arc, Weak, Cell, RefCell, OnceCell, make_mut), std::io buffering and contracts (BufReader, BufWriter, LineWriter, Stdout, vectored I/O, io::copy), std::fs durability and races (sync_all, rename, directory fsync, TOCTOU), std::process (Command without a shell, zombies, exit), std::time (Instant, SystemTime, Duration), std::thread (Builder, stack size, scoped threads, park), std::sync (mpsc internals and first-wait allocation, Mutex, RwLock, Condvar, Barrier, OnceLock, LazyLock); design patterns as written in Rust (newtype with repr(transparent), parse-don't-validate, typestate, builders, RAII guards with DropGuard, sealed and extension traits, conversions, error design, strategy with generics, enums or dyn, visitor versus enum and match, command with undo, observer through ownership, enum state machines, dependency injection for tests); the Rust API Guidelines checklist and anti-patterns with their Clippy lints; a verified mapping from C++ (drop order, moves, templates, exceptions, constexpr, dispatch, undefined behaviour, containers) with common mistranslations; and architecture for low-latency services (one owner per state, bounded SPSC hand-offs, hot and cold data, polling versus parking) with a compiled, allocation-free feed handler and order book. Use when choosing or reviewing a std collection, iterator pipeline, string or path type, smart pointer, channel or lock; when designing a type, API or error type; when translating C++ to Rust or reviewing such a translation; or when laying out threads and state for a latency-critical service.
---

# Rust standard library and design patterns

The standard library read as a set of contracts and costs, the classic patterns as Rust writes
them, and the architecture that follows from ownership when latency matters. Depth is in the
files under `references/`; this page is the map and the rules.

Facts were checked on 2026-12-07 against primary sources for Rust 1.100.1 (edition 2024): the
standard library documentation (stable channel), the library source at tag 1.100.1 and
hashbrown 0.17.1 (the version std depends on), the Rust Reference, the Rustonomicon, the
release notes, the Rust API Guidelines, the Clippy lint list, docs.rs and crates.io for the
crates named, the Linux man pages cited, and cppreference for the C++ side. Twelve Rust
programs are included; each was built and run on the Rust Playground with stable 1.100.1 in
debug and release, is clean under Clippy and unchanged by rustfmt, and the three that contain
`unsafe` (counting allocators) are clean under Miri with Stacked Borrows and with Tree Borrows.
Measured numbers (allocation counts, sizes) are labelled as such and come from those runs.
**Shell commands are checked against their manuals and not executed.**

Before acting: the repo's own collections, error types, lint levels, hasher and `rust-version`
win (`.claude/brainiac/BRAINIAC.md`). A change made for speed needs the measurement
`.claude/rules/rust/performance.md` asks for, and a hot path follows `.claude/rules/rust/hot-path.md`.
Adding a crate named here is a dependency decision (foundation 5); host settings (pinning,
isolation) are the user's.

## Which file to read

| Question | File |
|---|---|
| Which collection? What does each cost, hold in memory and allocate? `HashMap` hashers, churn and capacity; ordered queries; heaps; `indexmap`, `slab` | `references/collections.md` |
| What does an iterator pipeline cost? `size_hint`, `ExactSizeIterator`, `TrustedLen`; what `collect` and `extend` allocate; in-place collect; early exit | `references/iterators.md` |
| `str`, `String`, `OsStr`, `Path`, `CStr`, `Cow`: which, and the panics, allocations and path-traversal mistakes to avoid | `references/strings-paths-cow.md` |
| `Box`, `Rc`, `Arc`, `Weak`, `Cell`, `RefCell`, `OnceCell`: layout, cost of each operation, `make_mut`, when to use which | `references/pointers-and-cells.md` |
| `Read`/`Write` contracts, buffering and its data-loss traps, `Stdout`, vectored I/O, durable file replacement, file-system races, child processes | `references/io-fs-process.md` |
| Clocks, threads, scoped threads, `park`; what `mpsc` does underneath; `Mutex`, `RwLock`, `Condvar`, `Barrier`, `OnceLock`, `LazyLock` | `references/time-threads-sync.md` |
| Newtype, parse-don't-validate, typestate, builders, RAII guards, sealed and extension traits, conversions, error design | `references/patterns-types.md` |
| Strategy, visitor, command, observer, state machines, dependency injection; the classic catalogue translated | `references/patterns-behaviour.md` |
| The API Guidelines checklist annotated for performance; anti-patterns with their replacements and lints | `references/api-and-anti-patterns.md` |
| C++ to Rust: ownership, moves, drop order, generics, errors, `constexpr`, undefined behaviour, containers, mistranslations | `references/rust-for-cpp.md` |
| How to lay out threads and state for a low-latency service; order book and feed handler structures; a complete allocation-free example | `references/low-latency-architecture.md` |

Related skills: everyday idioms (ownership, traits, iterators, errors, async, testing) are in
`.claude/skills/rust-idioms/SKILL.md`, and the reasoning behind type-system, ownership and
architecture decisions in `.claude/skills/advanced-rust-engineering/SKILL.md`. Capacity rules
and allocation tooling: `.claude/skills/rust-memory-allocators/SKILL.md`. Queues, atomics and
locks in depth: `.claude/skills/rust-lock-free-concurrency/SKILL.md`. Async runtimes,
thread-per-core and wire codecs: `.claude/skills/rust-async-io-networking/SKILL.md`. Codegen,
bounds checks and build profiles: `.claude/skills/rust-compiler-codegen-build/SKILL.md`.
Profiling and latency measurement:
`.claude/skills/rust-debugging-profiling-observability/SKILL.md`. Linux threads, timers and
host tuning: `.claude/skills/rust-embedded-os-systems/SKILL.md`. `unsafe` and FFI:
`.claude/skills/rust-unsafe-ffi-security/SKILL.md`. Clients and caches kept off the hot
thread: `.claude/skills/rust-data-messaging/SKILL.md`.

## What the standard library costs on a hot path

- **Allocation hides in ordinary calls**: `collect` into a new container, `format!`,
  `to_string`, `String` per message (there is no small-string optimisation), `Box::new`,
  `Rc::new`, `Arc::new`, a `BTreeMap` insert (a node per few keys), a `HashMap` under key churn
  whose table holds fewer than twice its live keys (hashbrown 0.17.1 cleans up in place only
  below half full; measured), an `entry` call with an owned `String` key, a thread's first
  blocking wait on a std channel (measured: two allocator calls).
- **System calls hide too**: every `println!` (a global lock and a write; it panics if the
  write fails), `File` and socket I/O, `sync_all`, `thread::sleep`, a blocking `recv`, and a
  wake-up of a sleeping receiver (a futex call on the sender's thread on Linux).
- **Atomics on shared lines**: `Arc::clone` and drop, `Mutex::lock`, channel indices; each moves
  a cache line between cores when threads share it.
- **Indirection**: `Box<dyn Trait>` and `dyn` iterators (an indirect call per item and no
  inlining), node-based collections (a pointer chase per element), `Vec<Box<T>>`.
- **Checks that are cheap but not free**: bounds checks on indexing, `RefCell` borrow flags,
  UTF-8 boundary checks on slicing; iterators and typed values remove most of them.

The design goal that follows: decide at start-up (sizes, capacities, hashers, threads),
validate at the edge (parse into types), and keep the hot thread on owned, preallocated,
contiguous data with `Copy` messages in and out.

## Choosing

**A collection**: `Vec` or a slice first; `VecDeque` for a queue or a bounded window; an array
indexed by a bounded integer key (price levels, dense ids) where the key range allows;
`HashMap` with capacity for twice the peak live keys under churn; `BTreeMap` for ordered or
range queries off the hot path; `BinaryHeap<Reverse<_>>` for deadlines; `LinkedList` almost
never. Details: `references/collections.md`.

**A hasher**: the default (SipHash 1-3, randomly keyed) for anything an attacker can influence;
`rustc-hash`, `foldhash` or `ahash` only for trusted keys and only after a profile shows
hashing cost; no hashing for dense integer ids.

**Shared ownership**: none if possible (one owner, lend references, scoped threads); `Rc` on
one thread; `Arc` cloned at set-up, never per message; `Arc::make_mut` for copy-on-write
snapshots; an arena with indices for graphs.

**A hand-off**: `sync_channel(n)` (preallocated, bounded) as the std baseline; a dedicated
single-producer ring where a measurement shows the difference; never an unbounded `channel()`
on a path that can be overloaded.

**A pattern's form**: generics or an `enum` on hot paths, `dyn` at coarse boundaries; an
`enum` + `match` before a visitor; commands and events as small `Copy` enums; observers through
channels; state machines as enums; typestate where the state is known at compile time.

## Rules

**Standard library**

- **Size collections at start-up and prove the steady state allocation-free** with a counting
  allocator in a test; reserve twice the live keys for a `HashMap` with churn.
- **Look up with borrowed keys** (`&str` in a `HashMap<String, _>`); never build a `String` to
  ask a question; avoid `entry` with owned keys on a hit-heavy path.
- **Write honest `size_hint`s** for custom iterators; keep a reusable buffer and `extend` it
  instead of collecting per message; return `impl Iterator`, not `Box<dyn Iterator>`.
- **Slice text at character boundaries** (`get`, `floor_char_boundary`), treat file names as
  `OsStr`, and join untrusted paths component by component.
- **Handle every `BufWriter` flush and every `Write` result**; do not rely on `Drop` for I/O
  errors; use `write_all`, `read_exact` and bounded reads.
- **Replace files atomically** (temporary file, `sync_all`, `rename`, directory sync on Linux)
  and avoid check-then-act on the file system.
- **Reap every child process**; never build a shell command from input.
- **Use `Instant` for intervals and `SystemTime` only for timestamps**; never sleep to wait for
  another thread.
- **Join or scope every thread**; re-raise or handle a panic payload from `join`.

**Types and patterns**

- **Parse at the edge into types that cannot hold invalid values**; make constructors the only
  way in, including through `Deserialize`.
- **Use `#[repr(transparent)]` on newtypes whose layout matters**, and never `Deref` to inherit
  methods.
- **Put guards around state that must be restored**, with `#[must_use]`; never rely on a
  destructor for soundness, and give fallible clean-up an explicit method.
- **Keep error types small, typed, `Send + Sync + 'static` and `#[non_exhaustive]`** in
  libraries.
- **Prefer an `enum` for closed sets**, generics for hot dispatch, `dyn` for open sets at
  boundaries.
- **Design observers and callbacks around ownership** (channels, ids, deferred events), not
  shared mutable subjects.

**APIs**

- **Follow the API Guidelines checklist** (`references/api-and-anti-patterns.md`), and offer an
  allocation-free form (`render_into(&mut String)`) beside a convenient one for anything called
  per message.
- **Document allocation, blocking and locking** of public functions next to errors and panics.

**C++ translation**

- **Do not translate class hierarchies, shared pointers or out-parameters one to one**; translate
  the intent (`references/rust-for-cpp.md`).
- **Remember the differences that bite**: fields drop in declaration order; moves leave nothing
  behind; no SSO; no pointer stability in `HashMap` or `VecDeque`; overflow is defined (panic or
  wrap), never undefined.

**Architecture**

- **One owner per piece of state; messages, not shared locks, on the hot path.**
- **Every queue bounded and preallocated, with a written full-queue policy** (back-pressure
  where dropping corrupts state, drop-and-count where it does not).
- **Hot data contiguous and small; cold data elsewhere; sizes asserted at compile time.**
- **Poll on reserved cores, park elsewhere**; warm up anything that allocates on first use.

## How to see it

The user runs these; each file names its source.

| Question | Tool | File |
|---|---|---|
| Does this path allocate after warm-up? | A counting `#[global_allocator]` in a test (per thread for multi-threaded code) | `references/collections.md`, `references/low-latency-architecture.md` |
| Does this collection churn reallocate? | The same counter around a churn loop at the production key count | `references/collections.md` |
| Is the call inlined, the bounds check gone? | `cargo asm`, Compiler Explorer | `references/iterators.md` |
| How many system calls per message? | `strace -c -f`, `perf trace -s` (Linux) | `references/io-fs-process.md` |
| Are threads fighting over a cache line? | `perf c2c` | `references/pointers-and-cells.md` |
| Where does the time go, and what is the tail? | `perf stat`, `perf record`, HDR histograms at production rate | `references/low-latency-architecture.md` |
| Does a design rule hold across inputs? | Property tests; Miri for `unsafe` | `references/low-latency-architecture.md` |
| Which anti-patterns are present? | Clippy, with `pedantic` and `nursery` once as a review aid | `references/api-and-anti-patterns.md` |

## What this costs

- **Up-front sizing**: capacities, bands and slabs chosen at start-up need limits, rejection
  paths and monitoring of how close they run to full.
- **More types**: newtypes, parsed values and typestate add definitions and conversions; they
  pay back in checks removed from every later use.
- **More threads and queues**: one owner per state means a hand-off per boundary, each with a
  bound and a policy.
- **Cores for polling**: a spinning consumer uses a core even when idle.
- **Copies instead of sharing**: small `Copy` messages make this cheap; large values make it a
  cost to measure.
- **Implementation behaviour is not a promise**: growth factors, hash table internals, buffer
  sizes and channel internals named here are 1.100.1 behaviour; the tests that measure them
  are what keeps a design honest across upgrades.
