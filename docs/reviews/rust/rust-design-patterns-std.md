# Log: `rust-design-patterns-std` skill (new)

Date: 2026-12-07. Scope: `kit/.claude/skills/rust-design-patterns-std/` (`SKILL.md`, `NOTICE.md`
and eleven files under `references/`). The skill is new; nothing was imported. It serves task R9
(phase 4, "a language-depth skill from the books"): the standard library at depth, design
patterns as written in Rust, Rust for C++ engineers, and architecture for low-latency services.
The baseline `rust-idioms` skill was read and not repeated; each reference points to it, or to
`advanced-rust-engineering`, `rust-memory-allocators` and the other sister skills, for what they
already cover.

## How the content was verified

- **Toolchain:** the Rust Playground, stable channel, rustc 1.100.1 (2026-11-25 build), edition
  2024; rustfmt 1.11.0 and Clippy 0.1.100 of that toolchain with default lints; Miri on the
  Playground's nightly 1.102, once with `"aliasingModel": "stacked"` and once with `"tree"`.
- **Crates:** every example uses the standard library only. Crates named in the text
  (`rustc-hash` 2.1, `foldhash` 0.2, `ahash` 0.8, `hashbrown` 0.17, `indexmap` 2.14, `slab` 0.4,
  `smallvec`, `arrayvec`, `rtrb` 0.4, `bon` 3, `typed-builder` 0.23, `thiserror` 2,
  `unicode-segmentation` 1.13, `memchr` 2.8, `serde`'s `try_from` attribute) were checked on
  docs.rs and the crates.io API on 2026-12-07 for their current version, licence and what their
  own documentation says.
- **Published text is what was compiled.** Each example was written as a file, formatted with
  the Playground's rustfmt, checked, and inserted into the reference by a script. After the last
  edit a second script extracted every `rust` block from the published files and sent each to
  `/format` (must come back unchanged), `/clippy`, `/execute` in debug and release, and, when it
  contains `unsafe`, to `/miri` with both aliasing models. That final pass is the table below.
- **Web sources** were fetched with curl on 2026-12-07 (110 pages: the std pages of every type
  named, the Reference chapters, the Rustonomicon's `PhantomData` chapter, the API Guidelines
  chapters, the Clippy lint list, docs.rs pages, man7.org pages, cppreference pages) and the Rust
  and hashbrown sources were fetched at tags `1.100.1` and `v0.17.1`. Statements were checked
  against the fetched text; quotations are short and attributed.
- **Books:** the relevant chapters of the twelve books named in `NOTICE.md` were read by
  read-and-summarise passes that reported topics, pitfalls and suspect claims with line numbers;
  every claim used below was then read at its line in the book text and checked against the
  primary documentation or by compiling. No text or code from them is in the skill.

## Results: 12 Rust blocks

| File | Block | Run (debug and release) | Clippy | Miri (stacked / tree) |
|---|---|---|---|---|
| `collections.md` | 1 allocation behaviour of the collections | ok | clean | clean / clean (smaller sizes under `cfg(miri)`) |
| `iterators.md` | 1 size hints, collect, in-place collect, early exit | ok | clean | clean / clean (smaller sizes under `cfg(miri)`) |
| `strings-paths-cow.md` | 1 UTF-8, `Cow`, path joining | ok | clean (one `#[expect]` with a reason for the demonstrated `join_absolute_paths`) | no `unsafe` |
| `pointers-and-cells.md` | 1 layout, `make_mut`, `Weak`, cells | ok | clean | no `unsafe`; also ran clean under both models |
| `io-fs-process.md` | 1 durable replace, buffered I/O, child process | ok | clean | no `unsafe`; Miri stops at the directory `fsync` (unsupported operation) |
| `time-threads-sync.md` | 1 scoped threads, bounded hand-off, locks | ok | clean | no `unsafe` |
| `patterns-types.md` | 1 newtype, parsing, typestate, `DropGuard` | ok | clean | no `unsafe`; also ran clean under both models |
| `patterns-behaviour.md` | 2 strategy, visitor, command; observer, state machine, injected clock | ok | clean | no `unsafe` |
| `api-and-anti-patterns.md` | 1 anti-patterns and replacements | ok | clean | no `unsafe`; Miri reports the deliberately leaked `Rc` cycle as a leak |
| `rust-for-cpp.md` | 1 drop order, moves, `const fn`, overflow | ok | clean | no `unsafe` |
| `low-latency-architecture.md` | 1 feed handler and order book on two threads | ok | clean | clean / clean (smaller sizes under `cfg(miri)`) |

Measured values quoted in the text come from these runs on the Playground's shared x86-64
machine, and are labelled as one run where they vary:

- `collections.md`: 0 allocations for 200,000 pushes on a full `VecDeque` of capacity 64; key
  churn with 1,000 live keys made 1 allocation with `with_capacity(1000)` and 0 with
  `with_capacity(2000)`; a sorted `collect` into `BTreeMap` made 94 allocator calls and 1,000
  remove-insert pairs made 166. Identical in debug and release.
- `iterators.md`: 8 allocator calls to collect 488 filtered items; the in-place collect reused
  the source buffer; 4 items kept a capacity of 1,000.
- `pointers-and-cells.md`: `Box<u64>` 8, `Box<str>` 16, `Arc<[u8]>` 16, `Box<dyn Fn()>` 16,
  `String` 24 bytes.
- `low-latency-architecture.md`: 0 allocations on the book thread after start-up in debug and
  release with 400,000 messages; full-queue waits vary by run (0 to 8,704 seen).
- `time-threads-sync.md`: dropped ticks vary by run (2,964 to 7,132 seen); the assertions hold
  for any value.

### Probes run and not published

- **HashMap churn** (`probe_churn`): with capacity requested 1,000 the table reported 1,792;
  churn with 400, 500 or 800 live keys made no allocation, with 1,000 live keys one; `capacity()`
  fell during churn without allocating. This matches hashbrown 0.17.1's `reserve_rehash`
  (rehash in place only when the live keys fit in half the usable slots) and
  `capacity = items + growth_left`; it is the basis of the "twice the live keys" rule.
- **First blocking wait on a std channel** (`probe_firstwait`, debug and release): 2 allocator
  calls at a thread's first `recv_timeout`, 0 at the next two, 1 at the same thread's first wait
  on a second channel, 0 for `try_recv`. The 1.100.1 source explains it: a thread-local
  `Context` (an `Arc`) and the channel's list of waiters. An early version of the low-latency
  example, which blocked in `recv`, counted these two allocations after warm-up in one release
  run; the published version polls.
- **Sealed method** (`probe_sealed_method` and two variants): a trait method whose parameter
  type lives in a private module can be implemented around and called by the owning module, and
  both overriding and calling it from outside fail with E0603.
- **Default Clippy lints** (`probe_lints`): `large_enum_variant` and `ptr_arg` fire by default;
  `vec_box` and `box_collection` did not fire on public fields, which their documentation
  explains (`avoid-breaking-exported-api`, default true).
- **Compile-fail checks** for statements in the text: iterator invalidation (E0502), use after
  a move (E0382), a bare trait object `Box<std::fmt::Debug>` in edition 2024 (E0782), an
  explicit `drop` method call (E0040), `&mut` to a `static mut` (rejected: "creating a mutable
  reference to mutable static"), `extern "C" { ... }` without `unsafe` in edition 2024
  (rejected: "extern blocks must be unsafe"); and one that compiles: a shared borrow after the
  last use of a mutable borrow in the same scope (non-lexical lifetimes).

### Not compiled or not executed, and why

- **Shell commands** (`strace -c -f`, `perf trace -s`, `perf stat`, `perf c2c`, `cargo asm`):
  named with their purpose, checked against the kit's other skills and the tools' manuals, not
  executed.
- **Crates named but not used in code**: not compiled; their documentation was read on docs.rs.
- **Miri on the I/O example**: not possible (unsupported directory `fsync`); the example has no
  `unsafe`.

## Sources per file

| File | Primary sources |
|---|---|
| `SKILL.md` | The references below; `.claude/rules/hot-path.md`, `.claude/rules/performance.md`, `.claude/braniac/BRANIAC.md` for consistency |
| `collections.md` | std pages: `std::collections`, `Vec`, `VecDeque`, `LinkedList`, `HashMap`, `HashSet`, `RandomState`, `DefaultHasher`, `BTreeMap`, `BinaryHeap`, `Borrow`, slice; 1.100.1 source: `raw_vec/mod.rs`, `vec/mod.rs`, `vec_deque/mod.rs`, `btree/node.rs`, `btree/map.rs`, `binary_heap/mod.rs`, `std/src/hash/random.rs`, `std/Cargo.toml` (hashbrown 0.17.1); hashbrown v0.17.1 `src/raw.rs`, `src/control/group/{sse2,neon,generic}.rs`, `src/control/tag.rs`, README; docs.rs rustc-hash 2.1.4, foldhash 0.2.0, ahash 0.8.16, hashbrown 0.17.2 (`DefaultHashBuilder`, `entry_ref`, `Equivalent`), indexmap 2.14.2, slab 0.4.12; crates.io API |
| `iterators.md` | std pages: `std::iter`, `Iterator`, `ExactSizeIterator`, `FusedIterator`, `DoubleEndedIterator`, `TrustedLen`, `Extend`, `ControlFlow`, `Vec` (`FromIterator` allocation behaviour); 1.100.1 source: `vec/spec_from_iter_nested.rs`, `vec/mod.rs` (`extend_desugared`, `extend_trusted`), `vec/in_place_collect.rs`; Clippy lint list |
| `strings-paths-cow.md` | std pages: `str`, `String`, `std::ffi`, `OsStr`, `Path`, `PathBuf`, `Cow`, `std::fs` (TOCTOU), `fs::canonicalize`, `File::create_new`; release notes 1.77.0 (C string literals); crates.io unicode-segmentation 1.13.3, memchr 2.8.4; Clippy lint list (`join_absolute_paths`) |
| `pointers-and-cells.md` | std pages: `Box`, `std::rc`, `Arc` (`make_mut`, `into_inner`, `unwrap_or_clone`, `new_cyclic`), `std::cell`, `std::option` ("Representation"); Reference, "Type layout"; 1.100.1 source: `alloc/src/rc.rs`, `alloc/src/sync.rs` (`ArcInner`, `clone`, `drop`, `MAX_REFCOUNT`, `Weak::upgrade`) |
| `io-fs-process.md` | std pages: `Read`, `Write`, `BufReader`, `BufWriter`, `LineWriter`, `Stdout`, `Stdin`, `io::copy`, `std::fs`, `File`, `OpenOptions`, `fs::rename`, `fs::copy`, `fs::remove_dir_all`, `fs::read_dir`, `fs::canonicalize`, `Command`, `Child`, `std::process`, `process::exit`; 1.100.1 source: `std/src/io/stdio.rs`, `alloc/src/io/buffered/bufwriter.rs`, `std/src/sys/fd/unix.rs`, `std/src/sys/fs/unix.rs`; man7.org `rename(2)`, `fsync(2)`, `pipe(7)`; Clippy lint list |
| `time-threads-sync.md` | std pages: `Instant`, `SystemTime`, `Duration`, `thread::sleep`, `std::thread`, `thread::spawn`, `thread::scope`, `thread::park`, `available_parallelism`, `std::sync::mpsc`, `Sender`, `Receiver`, `std::sync`, `Mutex`, `RwLock`, `Condvar`, `Barrier`, `OnceLock`, `LazyLock`; release notes (1.67.0 crossbeam-channel merge, 1.72.0 `Sender: Sync`); 1.100.1 source: `sync/mpmc/{list,array,zero,context}.rs`, `sys/sync/thread_parking/{mod,futex}.rs`; man7.org `vdso(7)` |
| `patterns-types.md` | Rust API Guidelines (type safety, predictability, dependability, future proofing); std pages: `std::option`, `PhantomData`, `mem::DropGuard`, `Drop`, `Borrow`; Rustonomicon, "PhantomData"; Reference, "Type layout", "Method call expressions"; serde.rs container attributes; lexi-lambda.github.io (the 2019 article); crates.io bon 3.10.3, typed-builder 0.23.2, thiserror 2.0.21 |
| `patterns-behaviour.md` | Reference, "Trait objects"; API Guidelines (C-OBJECT, C-GENERIC); std pages: `std::sync::mpsc`, `std::mem` |
| `api-and-anti-patterns.md` | Rust API Guidelines checklist and every chapter; Clippy lint list (groups and default levels, configuration `avoid-breaking-exported-api`); std pages: `Deref`, `Borrow`, `Rc` |
| `rust-for-cpp.md` | Reference: "Destructors", "Behavior considered undefined", "Behavior not considered unsafe", "Unsafety", "Constant evaluation", "Operator expressions", "Trait objects", "Type layout"; std pages: `Copy`, `std::mem`, `Drop`, `HashMap`, `BTreeMap`; cppreference: destructors, `std::move`, `std::shared_ptr`, `std::unordered_map`, `std::vector::operator[]`, `constexpr`, undefined behaviour |
| `low-latency-architecture.md` | The measurements above; std pages: `std::sync::mpsc`, `std::hint`; the kit's lock-free, async-io, embedded-OS, data-messaging, memory-allocator and debugging skills for the mechanisms it points to |

## Errors found in the inputs

### Books

Line numbers refer to the supplied `.txt` files.

- **"Design Patterns and Best Practices in Rust" (Williams, 2026)**
  - Lines 13208 to 13214: says two fields of one struct cannot be borrowed mutably "in the same
    scope" because Rust "treats the entire struct as one borrowing unit". Wrong inside a
    function body: disjoint field borrows are accepted (`drain_borrowing` in
    `api-and-anti-patterns.md` borrows `self.buffer` and `self.stats` together). The same error
    was logged in `rust-data-messaging.md`.
  - Lines 4640 to 4645: describes using `unsafe` as having "bypassed the protection that the
    borrow checker had been providing". Misleading: the Reference's "Unsafety" chapter lists
    the few extra operations `unsafe` permits; references are still borrow-checked.
  - Lines 6461 to 6469: a singleton returning `&'static mut` from a `static mut`. Rejected in
    edition 2024 (probe above: "creating a mutable reference to mutable static").
  - Lines 13409 to 13412: a newtype "compiles to exactly the same representation" as its field.
    Guaranteed only with `#[repr(transparent)]` (Reference, "Type layout").
  - Lines 16648 to 16652: RAII clean-up "happens regardless of how the scope exits". Not with
    `panic = "abort"`, `process::exit` (its documentation: no destructors run) or `mem::forget`.
  - Lines 4829 to 4861: global state through `lazy_static`; std has `OnceLock` (1.70) and
    `LazyLock` (1.80), which the book itself uses later.
- **"Effective Rust" (Drysdale, 2024)**
  - Lines 5380 to 5388: "no way to 'upcast'" between trait objects (stated "as of Rust 1.70").
    Outdated: trait upcasting was stabilised in Rust 1.86 (release notes).
  - Lines 1559 to 1563: the `Error` trait "is not available" in `core`. Outdated: `core::error`
    is stable since Rust 1.81 (release notes).
  - "Object safety" is now called dyn compatibility in the Reference.
- **"Rust for C++ Developers" (Olson, 2026)**
  - Lines 2324 to 2329: while a mutable borrow is used, no other borrow may be used "in the same
    scope". Wrong model since non-lexical lifetimes: a borrow ends at its last use (probe above
    compiles a shared borrow after the last use of a mutable one in the same scope).
  - Lines 2617 to 2623: after a panic "Rust programs exit immediately". A panic unwinds the
    panicking thread by default; the process ends when the main thread panics (`std::thread`
    page) or with `panic = "abort"`; `JoinHandle::join` reports another thread's panic.
- **"Programming Rust" (Blandy and Orendorff, 2018)**
  - Lines 3393 to 3398: a vector grows to a buffer "twice as large" starting from one element.
    Not guaranteed (the `Vec` documentation states no growth strategy); in 1.100.1 the first
    allocation is 8, 4 or 1 elements by element size.
  - Lines 17927 to 17931: the hash map stores "cached hash codes". Outdated: std's map is a
    SwissTable port (hashbrown) that keeps 7 bits of each hash in a control byte, not hash codes.
  - Lines 18003 to 18006: "String implements Borrow<&str>". It implements `Borrow<str>` (the
    `String` page).
  - Lines 23176 to 23183: `Mutex::new` in a `static` is "error: function call in static". It is
    `const` since Rust 1.63.
  - Lines 20438 to 20441: `read` returns `io::Result<u64>`. It returns `io::Result<usize>`.
  - Scoped threads through crossbeam and `lazy_static` for globals are outdated (`thread::scope`
    since 1.63; `OnceLock`, `LazyLock`); `trim_left` and `trim_right` are deprecated since 1.33;
    `Error::description` (deprecated since 1.42) and `Error::cause` (since 1.33) are used.
- **"Rust Standard Library Cookbook" (Ferner and Durante, 2018)** (code and some prose are
  letter-shifted in the text extract; the words below were decoded)
  - Lines 9968 to 9972: `String` "is not Sync". Wrong: the `String` page lists `Send` and `Sync`.
  - Lines 3923 to 3926: `HashMap` `get` and `remove` return a `Result`. They return `Option`.
  - Lines 8055 to 8064: `BTreeMap` and `BTreeSet` store their nodes in a `Vec<Node>`. Wrong: in
    the 1.100.1 source each node is its own allocation (and `collections.md` counts them).
  - Lines 9253 to 9256: calling `drop` directly would clean up twice, "resulting in undefined
    behavior". The compiler rejects the call (E0040, probe above).
  - Lines 10250 to 10256: a channel "is not Sync". Outdated: `Sender` is `Sync` since Rust 1.72
    (release notes); `Receiver` still is not.
  - `env::set_var` and `env::remove_var` without `unsafe`: required in edition 2024.
- **"The Rust Programming Handbook" (Ciulla, 2025)**
  - Lines 17705 to 17708: `fs::copy` fails "if the destination exists". It overwrites the
    destination (the `fs::copy` page).
  - Lines 25849 to 25852: `extern "C" {` without `unsafe` in a book whose manifest uses edition
    2024; rejected there (probe above: "extern blocks must be unsafe").
  - RwLock writer starvation stated as general behaviour; std says the policy depends on the
    operating system.
- **"Rust: The Practical Guide" (Azam, 2025)**
  - Lines 5526 to 5529: `contains_key` returns an `Option`. It returns `bool`.
  - Lines 24680 to 24683: `Path::parent` returns `Option<Path>`. It returns `Option<&Path>`.
  - `thread::park` used without a loop; its documentation says it may return spuriously.
- **"Rust Essentials" (Balbaert, 2015)**
  - Lines 6575 to 6578: sending on a channel makes "a copy of the data". `send` moves the value;
    nothing is cloned. `thread::sleep_ms` (deprecated) and pre-1.0 syntax throughout.
- **"Rust Cookbook" (Dhinakaran, 2017)**
  - Lines 9192 to 9196: hash maps "shrink themselves when they have excess space". The
    `std::collections` page: collections never shrink automatically. `try!`,
    `Error::description` and bare trait objects (an error since edition 2021, E0782) throughout.
- **"Creative Projects for Rust Programmers" (Milanesi, 2020)**
  - Lines 13371 to 13376: overflow of basic operators "causes panic". Only with overflow checks
    on; otherwise the result wraps (Reference, "Behavior not considered unsafe").
  - Lines 16353 to 16359: const generics "in development in the nightly build". Stable since
    Rust 1.51 (release notes).
- **"The Rust Programming Language" (Klabnik and Nichols, 2018 print)**: bare trait objects
  (`Box<Draw>`, `Box<Fn()>`) and the `FnBox` workaround are pre-2021 forms; current editions of
  the book are online and were not used.
- **"Rust Programming By Example" (Gomez and Boucher, 2018)**: its asynchronous chapters
  (from about line 14755) depend on `tokio-core`, `tokio-io` and the nightly-only
  `futures-await` crate from a Git URL, all long superseded, and tell the reader to run
  `rustup default nightly`, which changes the toolchain for the whole machine (a step the kit
  leaves to the user). No claim from those chapters is used.

### Primary sources that need care

- **Rust API Guidelines**: the consuming-builder example writes `Box<io::Write + Send>`, a bare
  trait object that editions 2021 and later reject; C-OBJECT says "object-safe" and
  C-QUESTION-MARK mentions `try!`. The skill notes this where it uses the checklist.
- **`Stdout` documentation versus source**: the documentation says the handle is line-buffered
  when connected to a terminal; the 1.100.1 source uses a `LineWriter` in every case, with a
  FIXME. The skill states both.
- **`std::fs::rename`** does not promise atomicity; the skill takes it from `rename(2)` and says
  so for Linux only.

### Mistakes caught in drafts by the verification

Recorded because each one is a mistake a reader could make too:

- A size assertion `size_of::<Event>() == 24` was wrong (32 on 1.100.1); it became a
  compile-time upper bound, as the default representation promises no layout.
- Two examples captured a `&Receiver` in a spawned closure: rejected (E0277, `Receiver` is not
  `Sync`); the receiver is moved into the thread.
- The first version of the order book thread blocked in `recv` and allocated twice after
  warm-up in a release run; the cause (a thread's first blocking wait) was confirmed by a
  probe and the published version polls.
- Side-effecting calls inside `assert_eq!` (file reads, a method that updates a counter, a
  function that mutates its argument) were moved out of the assertions in every example.
- A `CappedDeref` that implemented only `Deref` could not demonstrate the bypass it claimed;
  `DerefMut` was added so the example shows it.

## Left unconfirmed

Nothing is marked unconfirmed. Statements that could not be confirmed were removed instead: a
time for `fsync` on common devices, that sockets implement vectored I/O (only `File` on Unix was
confirmed in the source), the claim that a closed pipe makes `println!` panic (it depends on how
the process treats `SIGPIPE`, which was not verified), a fixed size for a price level, and any
speed comparison between hashers, collections or dispatch forms.

## Consistency with the rest of the kit

Checked against `rust-idioms`, `advanced-rust-engineering`, `rust-memory-allocators`,
`rust-lock-free-concurrency`, `rust-data-messaging` and the rules: `Vec` growth not guaranteed
(first allocation 8/4/1), `sync_channel` allocation-free and Tokio's bounded `mpsc` allocating as
it fills, `Stdout` sharing one locked buffer, `redundant_clone` and `needless_collect` in
`nursery`, `PhantomData<fn() -> S>` for typestate markers, `std::hint::cold_path` stable since
1.95: all stated the same way. No disagreement with another skill was found.

## For the coordinator

- No root file was changed. The new skill needs the usual entries in `README.md`,
  `CHANGELOG.md` and `docs/roadmap.md`, and a version bump if the maintainer counts it as
  user-visible.
- `rust-idioms/SKILL.md` ("Related skills") and the table at the end of
  `advanced-rust-engineering/SKILL.md` do not yet point to this skill; adding a line to each is
  outside this task.
- No third-party content was imported. The API Guidelines' item identifiers are used as names
  and their descriptions are condensed in original words; whether that needs a line in
  `THIRD-PARTY-NOTICES.md` is the maintainer's call. `NOTICE.md` in the skill lists the books.
- `bash eng/check-kit.sh` passes with the skill in place.

## Final revision (2026-12-07)

An independent second read, on the day the skill was written, of every file (`SKILL.md`,
`NOTICE.md` and the eleven references), with the measured findings and the standard-library
facts re-checked against the 1.100.1 source and documentation, and against `FACTS-RUST.md`.

### Changes, each with its source

| File | Was | Now | Source |
|---|---|---|---|
| `references/collections.md` ("Looking up without allocating") | "`get_disjoint_mut` (1.86, on slices and `HashMap`) ... panics if two requested keys are equal" | The slice version returns `Err` for an out-of-range or repeated index (`GetDisjointMutError`); the `HashMap` version panics on equal keys; both check duplicates in O(n²). The slice form returning `Err` is what `rust-debugging-profiling-observability/references/ub-detection.md` compiles | `library/core/src/slice/mod.rs` and `library/std/src/collections/hash/map.rs` at tag 1.100.1 ("Panics if any keys are overlapping"; "currently has a time-complexity of O(n^2)") |
| `references/iterators.md` (what `collect` does) | "grows by reserving `lower + 1` more each time it fills" (reads as linear growth) | Each time it fills it calls `reserve(lower + 1)`, which grows the capacity to at least double (`grow_amortized`): this is what the measured 8 calls for 488 items show (4, 8, ... 512) | `alloc/src/vec/spec_from_iter_nested.rs`, `vec/mod.rs` (`extend_desugared`), `raw_vec/mod.rs` (`grow_amortized`: `max(cap * 2, required)`) at tag 1.100.1 |
| `references/time-threads-sync.md` (first blocking wait) | "registers itself in the channel's list of waiters" | Adds that the list is a `Vec` (`mpmc/waker.rs`) that allocates when it first grows, which accounts for the measured second allocation and for the one at a first wait on a second channel | `library/std/src/sync/mpmc/waker.rs` at tag 1.100.1 (`selectors: Vec<Entry>`, `Vec::new()`) |
| `references/rust-for-cpp.md` (mistranslations) | "`static mut` singletons: rejected by default in edition 2024" | Taking a reference to a `static mut` is denied by default in edition 2024 (`static_mut_refs`) and every access needs `unsafe`: the item itself is not rejected | Edition guide and `FACTS-RUST.md` ("`static_mut_refs` is deny-by-default") |
| `references/low-latency-architecture.md` (what the example demonstrates) | "No system call on either thread in steady state follows from the design (no blocking wait, no I/O, no allocation)" | Claimed for the book thread only; the feed thread in the example also runs the generator, whose `live` map and `ids` vector allocate | The example's own code (`feed`) |
| `references/patterns-types.md` (example) | `Symbol::as_str` and `Order::new` without `#[must_use]` | `#[must_use]` added | `kit/.claude/rules/coding-style.md`; Clippy `must_use_candidate` (pedantic) |

### The measured findings, re-checked

- **HashMap churn needs twice the live keys reserved.** std 1.100.1 depends on hashbrown
  **0.17.1** (`library/std/Cargo.toml` and `library/Cargo.lock` at the tag; crates.io now has
  0.17.2, which std does not use). In 0.17.1's `raw.rs`: `capacity_to_buckets` gives 2,048
  buckets for a request of 1,000 (`cap * 8 / 7`, next power of two), `bucket_mask_to_capacity`
  gives 7/8 of them (1,792); `reserve_rehash_inner` rehashes in place only when
  `new_items <= full_capacity / 2` (896 here) and otherwise resizes. So 1,000 live keys under
  churn reallocate once, and room for 2,000 keeps it at zero: the program's output (1, then 0)
  re-ran unchanged today, debug and release.
- **A thread's first blocking wait on a std channel allocates.** The mechanism in the 1.100.1
  source: `Context::with` creates the thread-local `Context` (an `Arc`) on first use, and the
  waiter registers in a `Vec` in the channel's `Waker`. `try_recv` and `try_send` touch neither,
  which matches `FACTS-RUST.md` (`sync_channel` allocates nothing as it fills) and the
  recorder of `rust-debugging-profiling-observability/references/latency-measurement.md`.
- Other measured outputs re-ran with the same numbers on stable 1.100.1: `VecDeque` ring 0,
  `BTreeMap` 94 and 166 calls, `collect` after `filter` 8 calls for 488 items, in-place collect
  reused the buffer with capacity 1,000, the book thread 0 allocations after start-up, the
  sizes printed by `pointers-and-cells.md`.

### Re-verified and found correct (in bulk)

- **Release versions** (`RELEASES.md`): `get_disjoint_mut` and `Vec::pop_if` 1.86;
  `extract_if` on `Vec` 1.87, `HashMap` 1.88, `BTreeMap` 1.91; `retain_mut` 1.61;
  `make_contiguous` 1.48; `first_key_value`/`pop_first` 1.66; `partition_point` 1.52;
  `peek_mut` 1.12; `floor_char_boundary`/`ceil_char_boundary` 1.91; `String::extend_from_within`
  1.87; `from_utf8_lossy_owned` 1.99; `File::create_new` 1.77; `try_exists` 1.63; `File::lock`
  1.89; `OnceLock::wait` 1.86; `LazyLock::get` 1.94; `Barrier::new` const 1.78; `new_cyclic`
  1.60; `DropGuard` 1.100; `cast_signed`, `is_multiple_of` 1.87; `build.warnings` (Cargo) 1.97.
- **1.100.1 source**: `B = 6` for `BTreeMap` nodes; `Vec` "does not guarantee the order in which
  elements are dropped"; `BinaryHeap::pop_if`, `drain_sorted`, `into_iter_sorted` unstable;
  driftsort's allocation note for `sort` (none for short, `len` for medium, then `len / 2`);
  `Stdout` always a `LineWriter` with the FIXME; `print_to` panics with "failed printing to";
  the `BufWriter` drop comment (in `alloc/src/io/buffered/bufwriter.rs`: the I/O traits now live
  in `core`/`alloc`); `write_all_vectored` and `is_*_vectored` unstable (`core/src/io/write.rs`,
  `alloc/src/io/read.rs`); the unbounded channel's blocks of 31 (`LAP = 32`); `oneshot` and
  `mpmc` unstable; `Weak::upgrade` through `try_update`; `Arc` orderings; `DropGuard::dismiss`
  documentation ("typically preferred ... instead of `mem::forget`"); the `Drop` note ("will
  likely abort"); `std::option` "Representation" (`Box<U>`, `&U`, `NonNull<U>` and
  `repr(transparent)` wrappers).
- **Clippy groups** (stable list): `fn_params_excessive_bools` pedantic; `rc_buffer`,
  `rc_mutex`, `mutex_atomic`, `mutex_integer`, `unwrap_used`, `expect_used` restriction;
  `vec_box` complexity and `box_collection` perf, both with `avoid-breaking-exported-api`
  defaulting to true; `large_enum_variant`, `iter_overeager_cloned` perf; `needless_collect`,
  `redundant_clone` nursery; `ptr_arg` style; `unused_io_amount` correctness (deny);
  `zombie_processes` and `join_absolute_paths` suspicious, with the conservative behaviour for a
  bound child described in the lint's text.
- **Crates** (crates.io API, 2026-12-07): indexmap 2.14.2, slab 0.4.12, rustc-hash 2.1.4,
  foldhash 0.2.0, ahash 0.8.16, hashbrown 0.17 (foldhash behind its default `default-hasher`
  feature), smallvec 1.16.6, arrayvec 0.7.9, unicode-segmentation 1.13.3, memchr 2.8.4 (its
  description names SIMD on x86_64, aarch64 and wasm32), bon 3.10.3, typed-builder 0.23.2,
  thiserror 2.0.21, rtrb 0.4.1, arc-swap 1.9.5; the rustc-hash and foldhash quotations match
  their documentation.
- Kit rules in the examples: the one `let _ =` on a `Result` (`CALLS.try_with`) carries its
  reason; `let _committed` keeps a value on purpose; no side effect inside an assertion; every
  `unsafe` block in the three counting allocators has its `// SAFETY:` proof.

### What was run (Rust Playground, stable 1.100.1, edition 2024)

| Block | Result |
|---|---|
| All 12 programs | rustfmt unchanged, ran in a debug build, Clippy clean; printed output identical to the text |
| `collections.md`, `iterators.md`, `low-latency-architecture.md`, `time-threads-sync.md` | Also run in release: the same counts (1 and 0 for the churn, 94 and 166 for `BTreeMap`, 8 calls for 488 items, 0 book-thread allocations); the feed waited 9,259 times and the hand-off dropped 7,154 ticks in those runs, numbers the text already calls scheduling-dependent |
| `patterns-types.md` (edited: `#[must_use]`) | rustfmt unchanged, debug and release, Clippy clean, clean under both Miri models |
| The three counting allocators (`collections.md`, `iterators.md`, `low-latency-architecture.md`) | Clean under Stacked Borrows and Tree Borrows with the `cfg(miri)` sizes |
| `patterns-behaviour.md` 1 and 2, `pointers-and-cells.md`, `rust-for-cpp.md`, `strings-paths-cow.md` | Clean under both Miri models |
| `api-and-anti-patterns.md` | Miri reports the deliberately leaked `Rc` cycle, as the text says |
| `io-fs-process.md` | Miri stops at the directory `fsync` ("only supported on file-backed file descriptors"), as the text says |
| `time-threads-sync.md` | No `unsafe`; exceeds the Playground's Miri time limit (the text claims no Miri run) |

`bash eng/check-kit.sh`: passes.

### Not settled, and outside this skill

- Nothing left unconfirmed in this skill's text.
