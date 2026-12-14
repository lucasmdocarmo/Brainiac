# Review log: advanced-rust-engineering, part 1

Reviewed 2026-11-25 and 2026-11-26. Scope: eight reference files of
`kit/.claude/skills/advanced-rust-engineering/references/` (Domains 1 to 7 and
`code-style-and-doctrine.md`), plus the new `SKILL.md`. The other eight references are in part 2.

## Method

- **Toolchain:** Rust Playground (`play.rust-lang.org`), stable channel = rustc 1.100.0 (2026-11-09),
  Clippy 0.1.100, edition 2024, debug mode. Miri on the Playground's nightly (1.102.0-nightly,
  2026-11-24). Crates as the Playground provides them: tokio 1.54.1, tokio-util 0.7.20,
  crossbeam-utils 0.8.23, bumpalo 3.20.3, smallvec 1.16.5, arrayvec 0.7.8, bytes 1.12.1.
- **Assembly checks:** Compiler Explorer (`godbolt.org`), compiler `r11000` (rustc 1.100.0),
  `-C opt-level=3`, targets x86_64-unknown-linux-gnu and aarch64-unknown-linux-gnu.
- **Sources:** fetched on the review dates. `RELEASES.md` means
  <https://github.com/rust-lang/rust/blob/master/RELEASES.md>. "Reference" means
  <https://doc.rust-lang.org/reference/>.
- **Fragments** were wrapped in a harness (imports, a `main`, `#![allow(dead_code)]` where an item is
  shown but not used). The published text is the code that was compiled, without the harness.
- **Timing and percentage figures** with no source were removed, as the brief requires. Each removal
  is listed under the file.

Depth per file is stated at the top of each section: "full" means every checkable claim was looked up
or compiled; "spot" means the file was read through and only the listed claims were checked.

---

## 1. `concurrency-and-memory-model.md` (Domain 4) — full

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | `Cell<T>`: `Send` "Yes" | "Yes (if `T: Send`)" | <https://doc.rust-lang.org/std/cell/struct.Cell.html> (`impl<T> Send for Cell<T> where T: Send`) |
| 2 | `Mutex<T>`: `Send` "Yes" | "Yes (if `T: Send`)" | <https://doc.rust-lang.org/std/sync/struct.Mutex.html> (`impl<T: ?Sized + Send> Send for Mutex<T>`) |
| 3 | `MutexGuard` is `!Send` because "some platforms require unlock on the locking thread" (not stated by std) | States the fact std documents: an explicit `impl !Send` | <https://doc.rust-lang.org/std/sync/struct.MutexGuard.html> |
| 4 | "Rust uses the C++20 memory model." | Atomics follow the C++20 atomics rules without `consume`; data races are UB; the rest of the memory model is not decided | <https://doc.rust-lang.org/std/sync/atomic/index.html> ("Memory model for atomic accesses"), <https://doc.rust-lang.org/reference/memory-model.html> |
| 5 | `Acquire`/`Release` described as limits on instruction reordering | Described as std does, by the ordering between a `Release` store and the `Acquire` load that reads it | <https://doc.rust-lang.org/std/sync/atomic/enum.Ordering.html> |
| 6 | "On AArch64, every ordering above `Relaxed` emits real barrier instructions"; x86 `SeqCst` store is "`mfence` or `lock xchg`" | What rustc 1.100 emits: x86-64 all `mov` except `SeqCst` store = `xchg`; AArch64 `ldr`/`str` for `Relaxed`, `ldar` for `Acquire`/`SeqCst` loads, `stlr` for `Release`/`SeqCst` stores. No barrier instruction is emitted. | Measured on Compiler Explorer (see Method) |
| 7 | **SPSC queue was unsound.** `push(&self)` and `pop(&self)` were safe methods on a type with `unsafe impl Sync`, so safe code could call `push` from two threads: a data race. The "exactly one producer" rule lived only in a comment. | The queue is private; `spsc()` returns one `Producer` and one `Consumer`, neither `Clone`, with `push(&mut self)` / `pop(&mut self)`. The compiler now enforces what the `unsafe impl Sync` assumes. | Reference, "Behavior considered undefined" (data races): <https://doc.rust-lang.org/reference/behavior-considered-undefined.html>; kit foundation 1 (safe API around unsafe) |
| 8 | SPSC: no constructor (the loom test called an undefined `make_queue()`), `N` a power of two only by comment, values still queued were leaked on drop | `spsc()` builds the array with an inline `const` block; `const { assert!(N.is_power_of_two() && N >= 2) }` rejects a bad `N` at compile time; `Drop` drops queued values | Compiled; `spsc::<u8, 6>()` fails with E0080 as intended. Inline const: RELEASES.md 1.79 |
| 9 | "throughput drops by roughly an order of magnitude" without padding | Removed the figure; says what padding does and to measure. Added that `CachePadded` aligns to 128 bytes on x86-64 and AArch64. | <https://docs.rs/crossbeam-utils/0.8.23/crossbeam_utils/struct.CachePadded.html> |
| 10 | ABA fix: "Tagged pointers (`AtomicU128` ...)" | std has no 128-bit atomic; says so | <https://doc.rust-lang.org/std/sync/atomic/index.html> (types listed: 8 to 64 bit, `Isize`/`Usize`, `Bool`, `Ptr`) |
| 11 | Hazard pointers: "Bounded memory, O(threads) scan per reclamation"; epochs: "Amortized, low overhead" | Kept the mechanism, removed the unsourced complexity and cost claims | <https://docs.rs/haphazard/latest/haphazard/>, <https://docs.rs/crossbeam-epoch/latest/crossbeam_epoch/> |
| 12 | Locks table: "~15–20 ns", "~10 ns", "µs range", "Read ~ one atomic load", "Lowest latency uncontended" | Timings removed. Table now states documented facts: futex-based std locks (Linux 1.62, Windows 1.78), poisoning, parking_lot's one byte and fairness, RwLock policy not guaranteed | RELEASES.md 1.62 and 1.78; <https://doc.rust-lang.org/std/sync/struct.Mutex.html>; <https://doc.rust-lang.org/std/sync/struct.RwLock.html>; <https://docs.rs/parking_lot/latest/parking_lot/type.Mutex.html>; <https://docs.rs/arc-swap/latest/arc_swap/> |
| 13 | `RwLock`: "Writer starvation risk under read load" | "Reader/writer priority depends on the OS; std guarantees no policy" | <https://doc.rust-lang.org/std/sync/struct.RwLock.html> |
| 14 | "hold the lock for a ... stated number of nanoseconds"; "converts a µs critical section into a ms one and shows up as p999 collapse" | Figures removed; points to `.claude/rules/performance.md` | brief rule 5 |
| 15 | loom "exhaustively explores thread interleavings under a bounded model" | Worded as loom's docs do (permutes executions valid under the C11 model). Added that the queue must use loom's types under `cfg(loom)` and that loom's `UnsafeCell` API differs. | <https://docs.rs/loom/latest/loom/>, <https://docs.rs/loom/latest/loom/cell/struct.UnsafeCell.html> |
| 16 | loom test used `make_queue()` and `q.push` through an `Arc`; its assertion (`got.is_none() \|\| got == Some(1)`) could not fail for a lost value | Rewritten for the handle API; pops again after the join and asserts `Some(1)` | Same logic run with `std::thread` under Miri: pass |
| 17 | Scaling checklist "in order of frequency" | "check these five causes" (the ranking had no source) | brief rule 3 |
| 18 | "Allocator contention — thread count exceeds allocator arenas" | "threads contend inside the allocator ... measure" | not confirmable in general |
| 19 | `perf stat -e LLC-load-misses` | `perf stat -d` (the man page documents `-d` as adding L1 and LLC data-cache events; the event alias is hardware-dependent) | <https://man7.org/linux/man-pages/man1/perf-stat.1.html> |
| 20 | `tokio::sync::broadcast`: "lagging receivers get an error" | names the error, `RecvError::Lagged` | <https://docs.rs/tokio/1.54.1/tokio/sync/broadcast/index.html> |

### Checked and found correct

- `Send`/`Sync` definitions and "`T: Sync` iff `&T: Send`" (Nomicon, "Send and Sync"); `Rc` neither;
  `RefCell<T>: Send` if `T: Send`, never `Sync`; raw pointers neither; `MutexGuard: Sync` if `T: Sync`;
  `Arc<T>` needs `T: Send + Sync` for both (std impl lists).
- `Relaxed` and `SeqCst` descriptions (std `Ordering`).
- `std::sync::mpsc` is multi-producer single-consumer; `crossbeam-channel` is MPMC with `select!`,
  bounded and unbounded; `tokio::sync::watch` keeps the latest value (crate docs).
- loom version `0.7`, the `[target.'cfg(loom)'.dependencies]` form and
  `RUSTFLAGS="--cfg loom" cargo test --release` (loom docs).
- `perf c2c record` / `report` and `perf lock` exist (man7.org man pages).
- Amdahl arithmetic (10% serial gives a 10× ceiling).

### Compile, Clippy, Miri

| Block | Build (stable 1.100, ed. 2024) | Clippy | Miri |
|---|---|---|---|
| SPSC queue (with a two-thread driver: 200 `String`s through a queue of 8, then values left queued for `Drop`) | pass | clean | pass, no UB, no leak |
| loom test | **not compiled**: loom is not on the Playground. Its body was run with `std::thread` in place of `loom::thread`, 50 iterations under Miri: pass. Marked as not compiled in the text. | - | - |

### Left as the author wrote it (not checkable, opinion or advice)

Advice on bounded channels, "compute outside, mutate inside", when `Arc` is enough.

---

## 2. `ownership-and-lifetimes.md` (Domain 1) — full

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | **Wrong:** "`if mutex.lock().unwrap().flag { mutex.lock() ... }` where the guard lives for the whole `if` body (deadlock)" | The condition of a plain `if`/`while` is a temporary scope: the guard is dropped before the body. The hazard is the scrutinee of `match` and `if let`. Examples changed accordingly. | Reference, "Destructors", temporary scopes: <https://doc.rust-lang.org/reference/destructors.html>. Run on the Playground: `try_lock` succeeds inside the `if` body, fails inside the `if let` body and the `match` arm. |
| 2 | **Wrong as written:** "`let _ = guard;` drops immediately" | `let _ = mutex.lock();` drops the temporary guard at the end of the statement; `let _ = existing_variable;` neither moves nor drops it. Added that the first form is rejected for std guards by `let_underscore_lock` (deny by default). | Run on the Playground (after `let g = m.lock().unwrap(); let _ = g;` the mutex is still locked). Lint: <https://doc.rust-lang.org/rustc/lints/listing/deny-by-default.html>, RELEASES.md 1.65 |
| 3 | Edition 2024 temporary-scope changes absent, although the section is about exactly this | Added one bullet: `if let` scrutinee temporaries drop before `else`; tail-expression temporaries drop before locals | <https://doc.rust-lang.org/edition-guide/rust-2024/temporary-if-let-scope.html>, <https://doc.rust-lang.org/edition-guide/rust-2024/temporary-tail-expr-scope.html>. Both run: the same program is E0597 in edition 2021 and compiles in 2024. |
| 4 | Error names from old compilers: "cannot move out of borrowed content", "borrowed value does not live long enough" | Current wording with error codes E0499, E0502, E0597, E0507 | Each produced on rustc 1.100 |
| 5 | "`lifetime may not live long enough` in a closure" for a closure that borrows and is stored beyond the frame | That case is E0373 "closure may outlive the current function" | Produced on rustc 1.100 |
| 6 | HRTB row: fix is "Annotate `for<'a>` explicitly on the bound"; message "implementation of Trait is not general enough" | The message names `Fn`/`FnOnce`; the bound usually already has `for<'a>`, the closure was inferred too narrowly. Fix: write the closure where the bound is the expected type, or pass it through an identity function with the bound. | Compiled: `let f = \|s\| s; apply(f)` fails with that message; `apply(\|s\| s)` and `constrain(\|s\| s)` compile |
| 7 | "Pre-NLL (2015 lexical borrows) this failed. The current checker (and its successor, Polonius ...) ends the region at the last use." Read as if Polonius were in use. | NLL versions stated (1.31 for edition 2018, 1.36 for 2015). Polonius: not stable in 1.100, nightly `-Zpolonius` only. | RELEASES.md 1.31 and 1.36; <https://rust-lang.github.io/polonius/current_status.html>; <https://doc.rust-lang.org/nightly/unstable-book/compiler-flags/polonius.html>; the canonical Polonius case (return a reference from one `match` arm, mutate in the other) still fails with E0502 on stable 1.100 |
| 8 | `PhantomData<T>`: "inherits `T`'s variance" | "covariant in `T`"; choose `T` to get the variance needed | Reference, "Subtyping and variance" table: <https://doc.rust-lang.org/reference/subtyping.html> |
| 9 | Elision "on function signatures only"; rule 3 "if one input is `&self`" | Also `fn` pointer types and `Fn*` bounds; rule 2 counts written lifetimes too; rule 3 is about the receiver | <https://doc.rust-lang.org/reference/lifetime-elision.html> |
| 10 | "`Drop` cannot be called manually" | "`Drop::drop` cannot be called explicitly (E0040)"; field move-out tagged E0509 | Both produced on rustc 1.100 |
| 11 | "a generator holds references across `await` points" | "the future of an `async fn` or `async` block" (and the compiler makes it `!Unpin`) | Compiled: an `async` block does not satisfy `T: Unpin` (E0277) |
| 12 | "`Pin::new_unchecked` is the unsafe promise that the value is already at its final address" | "that the pointee will not be moved again until it is dropped" | <https://doc.rust-lang.org/std/pin/struct.Pin.html#method.new_unchecked> |
| 13 | `Cell<T>`: "copy in/out only", "`Copy` payload" | `get` needs `T: Copy`; `set`, `replace`, `take` do not | <https://doc.rust-lang.org/std/cell/struct.Cell.html>; compiled with `Cell<String>` |
| 14 | Interior-mutability table: "Uncontended ~20 ns; contended: syscall, hundreds of ns to µs", "Read is nearly free", "Single instruction plus ordering cost", "Free" | Figures removed; qualitative mechanism kept; one line says the table orders, not times | brief rule 5 |
| 15 | RPIT in edition 2024 "captures all in-scope lifetimes"; "`+ use<>` narrows it" | Captures all in-scope generic parameters, lifetimes included; `use<...>` is Rust 1.82+, any edition | <https://doc.rust-lang.org/edition-guide/rust-2024/rpit-lifetime-capture.html>; RELEASES.md 1.82. Compiled: `+ use<'a>` and `+ use<>` let the result outlive an uncaptured argument; without the bound it is E0597. |

### Checked and found correct

- Variance table rows for `&'a T`, `&'a mut T`, `UnsafeCell`/`Cell`/`RefCell`, `fn(T) -> U` (Reference,
  "Subtyping and variance"). The `&mut Vec<&'long str>` example compiled as an error.
- `PhantomData<&'a T>`, `PhantomData<*mut T>` (invariant, `!Send + !Sync`) and `PhantomData<fn() -> T>`
  (covariant, `Send + Sync`) (Nomicon, "PhantomData" table).
- Drop order: locals in reverse declaration order, struct fields in declaration order, tuple fields in
  order, slice/`Vec` elements first to last (Reference, "Destructors").
- NLL region ends at the last use; a `Drop` impl counts as a use at scope end (compiled).
- `PhantomPinned` is `!Unpin` (std docs; compiled).
- `RefCell` panics on a conflicting borrow (std docs).

### Compile, Clippy, Miri

The file has no Rust code blocks (its fenced blocks are diagrams). 17 small programs were compiled on
stable 1.100 to confirm the diagnostics and behaviours listed above.

### Left as the author wrote it

The index "costs one add" remark and the API design advice (opinion, not checkable).

---

## 3. `traits-and-type-system.md` (Domain 2) — full

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | **Wrong:** "`Result<(), Box<dyn Error>>` is one pointer wide." | Two pointers: it is the size of `Box<dyn Error>`, a wide pointer; `Ok(())` adds nothing | Measured: `size_of::<Result<(), Box<dyn Error>>>() == 16`, `size_of::<Box<dyn Error>>() == 16` on x86-64. Guarantee: <https://doc.rust-lang.org/std/result/index.html#representation> |
| 2 | **Contradiction in the example:** `to_vec` had `where Self: Sized`, while the blanket-impl comment said `dyn Encoder` gets the sugar. With the bound, `dyn Encoder` cannot call `to_vec`. | Bound removed (it was not needed: `to_vec` has no type parameters). `(&dyn Encoder).to_vec()` now compiles and runs. Comment "NRVO-equivalent, no copy" replaced by what happens (the `Vec` is moved, the buffer is not copied). | Compiled and run |
| 3 | Section used only the old term "object safety"; rules incomplete and one wrong ("no associated constants used through the object") | Heading keeps the old name and adds the current one; rules restated from the Reference: any associated constant, a `Sized` supertrait, a generic associated type, an `async fn` or `-> impl Trait` method (without `Self: Sized`) each make the trait not dyn compatible | <https://doc.rust-lang.org/reference/items/traits.html#dyn-compatibility>; E0038 "is not dyn compatible" produced on 1.100 for each case |
| 4 | Dispatch table: "~2–5 ns cold, near-free when the branch predictor learns one target"; "A `dyn` call in a loop that would otherwise vectorize costs 10–50×, not 2×" | Figures removed; mechanism kept; pointer to `.claude/rules/performance.md` | brief rule 5 |
| 5 | "Inlining: No" for `dyn` | "Not through the vtable call, unless the optimizer can prove the concrete type" | An absolute "no" is not guaranteed by any source; LLVM may devirtualize |
| 6 | "Fat pointer ... (16 bytes)" | "(16 bytes on a 64-bit target)" | Measured `size_of::<&dyn Encoder>() == 16` on x86-64 |
| 7 | First code block used `Write` and `io` without importing them | `use std::io::{self, Write};` added | Did not compile as published |
| 8 | Orphan rule stated only in its simple form | One sentence adds the exact rule for generic impls | <https://doc.rust-lang.org/reference/items/implementations.html#orphan-rules> |
| 9 | Comment "zero-cost: Millis is repr-transparent to u64 after codegen" (the struct has no `repr(transparent)`; default layout is unspecified) | Comment describes the line; the prose now says what `#[repr(transparent)]` guarantees | <https://doc.rust-lang.org/reference/type-layout.html#the-transparent-representation> |
| 10 | "at millions of events per second" | "on a hot path"; added that a trait with a GAT is not dyn compatible | Reference, dyn compatibility |
| 11 | `PhantomData<fn() -> S>` "to avoid claiming ownership or affecting variance" (it is covariant in `S`, like `PhantomData<S>`) | "does not claim to own an `S`, and it is `Send + Sync` whatever `S` is" | Nomicon, PhantomData table: <https://doc.rust-lang.org/nomicon/phantom-data.html> |
| 12 | "Power-of-two `N` turns `% N` into `& (N - 1)`" (a statement about the optimizer, unsourced) | Advice to write the mask; const-generic limits tagged "stable Rust 1.100" with the actual diagnostic | Compiled: `[T; N * 2]` and `const X: f32` are rejected. <https://doc.rust-lang.org/reference/items/generics.html#const-generics> |
| 13 | Niche section presented all cases as equal | Says which are guaranteed (`&T`, `&mut T`, `Box<T>`, `NonNull<T>`, `fn`, `NonZero*`) and that the rest is an optimization; "`Option<u32>` is 8" tagged with the compiler version; "pointer-free" corrected to "one word" | <https://doc.rust-lang.org/std/option/index.html#representation>; sizes measured |
| 14 | "A `Result<T, E>` where `E` is 200 bytes makes every return copy 200 bytes" | "is at least as large as `E`" (what is certain); pointer to `.claude/rules/error-handling.md` | layout fact; the copy claim is codegen-dependent |

### Checked and found correct

- GATs stable in 1.65; trait upcasting compiles on stable (stabilised 1.86, RELEASES.md).
- Associated type versus generic parameter guidance (`Iterator::Item`, `From<T>`).
- Sealed-trait pattern compiles and a downstream impl needs the private supertrait.
- ZST facts: `Vec<()>` does not allocate and reports capacity `usize::MAX` (std `Vec` docs, measured);
  `HashSet<T>` is a `HashMap<T, ()>` (std `HashSet` docs).
- `Option<&T>`, `Option<Box<T>>`, `Option<NonZeroU64>` sizes (8, 8, 8), `Option<NonZeroU32>` 4 (measured).
- thiserror `#[source]`, anyhow `.context(...)`, `cargo llvm-lines`, `cargo bloat` (their own docs).
- `generic_const_exprs` is still not stable in 1.100 (compile error above).

### Compile, Clippy, Miri

| Block | Build | Clippy |
|---|---|---|
| Thin generic wrapper (`write_all`) | pass (after adding the `use`) | clean |
| `Encoder` / `EncoderExt` | pass, `dyn Encoder` call verified | clean |
| `Millis` newtype | pass | clean |
| `LendingIterator` | pass, with a sample impl | clean |
| Sealed `Codec` | pass | clean |

No `unsafe` in this file, so no Miri run.

### Left as the author wrote it

"dynamic dispatch is rarely the bottleneck", "the most common cause of 'my trait is unusable'" and the
typestate and error-design advice: judgement, not checkable facts. Not removed.

---

## 4. `async-and-runtimes.md` (Domain 5) — full

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | **Wrong:** "a `dyn` trait object used across `tokio::spawn` needs either `#[trait_variant::make(Send)]` or the `async-trait` macro" | Two separate limits. (a) Generic callers cannot name the future's `Send`-ness: fix with `-> impl Future + Send` or `trait_variant::make(Send)`. (b) A trait with `async fn` is not dyn compatible at all, and `trait_variant` does not change that: `dyn` needs `async-trait` or a hand-written boxed future. Added the `async_fn_in_trait` lint. | <https://blog.rust-lang.org/2023/12/21/async-fn-rpit-in-traits/>; <https://docs.rs/trait-variant/latest/trait_variant/attr.make.html>; <https://docs.rs/async-trait/latest/async_trait/>; Reference, dyn compatibility. Compiled: `tokio::spawn` of `t.fetch()` with `T: Fetch + Send + Sync + 'static` fails ("future cannot be sent between threads safely"); `&dyn` of an async-fn trait is E0038. |
| 2 | **Wrong:** `current_thread` "removes `Send` bounds" | `tokio::spawn` requires `Send` on both flavours; `!Send` tasks need `LocalSet` + `spawn_local`. Also noted from the docs: no LIFO slot on the current-thread runtime. | <https://docs.rs/tokio/1.54.1/tokio/task/fn.spawn.html>; <https://docs.rs/tokio/1.54.1/tokio/task/struct.LocalSet.html>; <https://docs.rs/tokio/1.54.1/tokio/runtime/index.html>. Compiled: `tokio::spawn` of an `Rc`-holding future on a `new_current_thread` runtime is rejected; `spawn_local` in a `LocalSet` runs. |
| 3 | **Wrong:** `Unpin` covers "all `Copy` types" | Auto trait for almost every type; exceptions are `PhantomPinned`, compiler-generated futures and types containing them | <https://doc.rust-lang.org/std/marker/trait.Unpin.html>. Compiled: a `#[derive(Clone, Copy)]` struct holding `PhantomPinned` is not `Unpin`. |
| 4 | Budget "on the order of 128" | "128 in the source of tokio 1.54; an implementation detail" | <https://github.com/tokio-rs/tokio/blob/tokio-1.54.1/tokio/src/task/coop/mod.rs> (`Budget(Some(128))`); the module docs give no number |
| 5 | "a 10 ms compute loop ... blocks the thread for 10 ms"; "hundreds of tasks"; "dramatically tighter p999"; "millions of small I/Os ... the difference between syscall-bound and not"; "will cut p999"; "Lowest-overhead network services"; "best ecosystem, good throughput" | Figures and unsourced performance claims removed or turned into "measure" | brief rule 5 |
| 6 | "holding a `MutexGuard` across `.await` is both a `Send` error and a design error" | Names the std guard, says when it becomes an error, cites the Clippy lint | `.claude/rules/performance.md`; std `MutexGuard: !Send` |
| 7 | "`tokio::spawn` ... boxes/pins internally"; "Holding a future in a struct means `Pin<Box<dyn Future>>` or `pin!` on the stack" (`pin!` cannot pin a struct field) | Reworded; `pin!` tagged Rust 1.68 | <https://doc.rust-lang.org/std/pin/macro.pin.html>, RELEASES.md 1.68 |
| 8 | Scheduler diagram had no version or source | Added: as documented for tokio 1.54 ("behavior at the time of writing"), local queue 256 tasks, steal moves half; "kept cache-warm"/"cold core" softened | <https://docs.rs/tokio/1.54.1/tokio/runtime/index.html> |
| 9 | `monoio`: io_uring only | io_uring with epoll and kqueue fallback drivers | <https://docs.rs/monoio/latest/monoio/> |
| 10 | "select on the `JoinHandle`" | "select on `&mut handle`" (documented cancel safe; dropping a handle detaches) | <https://docs.rs/tokio/1.54.1/tokio/task/struct.JoinHandle.html> |
| 11 | `spawn_blocking` "(for I/O-ish blocking)" | "(for blocking calls; such a task cannot be aborted once started)" | <https://docs.rs/tokio/1.54.1/tokio/task/fn.spawn_blocking.html> |
| 12 | "`TaskTracker`/`JoinSet`" without paths; "with a `watch` channel" | Full paths (`tokio_util::task::TaskTracker`, `tokio::task::JoinSet`) | <https://docs.rs/tokio-util/0.7.20/tokio_util/task/task_tracker/struct.TaskTracker.html> |
| 13 | "Kubernetes sends SIGTERM then waits `terminationGracePeriodSeconds`" | adds the SIGKILL that follows | <https://kubernetes.io/docs/concepts/workloads/pods/pod-lifecycle/#pod-termination> |
| 14 | `Future` trait block did not compile as shown (no imports); `select!` block is a fragment | Imports added; the fragment is labelled as one | compiled |
| 15 | "size = max over all variants"; "the future's size is the maximum live set ... and nesting them multiplies" | "at least the largest variant"; contains the futures it awaits. Exact layout is not specified anywhere. | no source for the exact formula |

### Checked and found correct

- `Future::poll` signature and the waker contract (std docs).
- Async blocks and `async fn` futures are `!Unpin` (compiled).
- `tokio::spawn` bounds: `F: Future + Send + 'static`, `F::Output: Send + 'static`.
- `yield_now`, `spawn_blocking` plus the docs' pointer to rayon for CPU-bound work.
- tokio-console needs `--cfg tokio_unstable` and `console-subscriber` (console-subscriber docs).
- LIFO slot, bounded local queue, steal-half, global queue (tokio `runtime` docs).
- `glommio`: thread-per-core, io_uring, Linux-only (crate docs).
- `mpsc::Receiver::recv` is cancel safe (tokio docs). `select!` drops the losing branches (tokio docs).
- `CancellationToken` (`cancel`, `cancelled`, `child_token`), `async fn` in traits stable in 1.75.
- `async-trait` returns `Pin<Box<dyn Future + Send + 'async_trait>>` (crate docs).

### Compile, Clippy, Miri

| Block | Build | Clippy |
|---|---|---|
| `Future` trait declaration (in a module, with its imports) | pass | clean |
| `select!` fragment, wrapped in `#[tokio::main] async fn main` with stub functions; plus the three remedies (direct, `pin!` outside a loop, `&mut JoinHandle`) | pass, runs | clean |

No `unsafe`, no Miri run. Async closures (stable 1.85, RELEASES.md) are not mentioned in the file and
were not added.

### Left as the author wrote it

The graceful-shutdown sequence and the checklist (advice). The readiness-probe ordering is Domain 13's
subject and was not re-verified here.

---

## 5. `memory-and-allocation.md` (Domain 3) — full

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | **Wrong for its stated use:** `repr(packed)` for "wire formats" | `repr(C, packed)`: `packed` alone gives no guarantee about field order | <https://doc.rust-lang.org/reference/type-layout.html#the-alignment-modifiers> ("on its own, packed does not provide any guarantee about field ordering") |
| 2 | "taking a reference to a packed field is UB, use `addr_of!`" | It is a compile error (E0793, hard error since 1.69) because it would be UB; copy the field or use `&raw const` (1.82) with `read_unaligned` | Compiled: E0793. RELEASES.md 1.69 and 1.82. Reference example in the same section. |
| 3 | "`repr(Rust)` reorders fields to minimize padding" stated as the definition | Field order is unspecified; rustc uses that to reduce padding. Example output tagged with compiler and target. | <https://doc.rust-lang.org/reference/type-layout.html#the-rust-representation> |
| 4 | `repr(transparent)`: "single non-ZST field" | "the single field that is not a zero-sized, align-1 type" | Reference, transparent representation |
| 5 | Layout example produced a `dead_code` warning (fields never read; the unused `#[derive(Debug)]` does not count as a read) | Derive removed; `#[expect(dead_code, reason = ...)]` with the reason, as `.claude/rules/coding-style.md` asks. Comment no longer asserts a specific field order. | Compiled: warning before, clean after; prints `size=16 align=8`. The `repr(C)` variant measured at 24 bytes. |
| 6 | Cost table: "20–40 ns", "100 ns – several µs", "~1 ns", "~20 cycles", "100s of cycles", "likely L1", "This is the p999 source" | Figures removed. Column now says what each operation does and what std guarantees (amortized O(1) push, growth strategy not guaranteed, `Arc::clone` is a `Relaxed` `fetch_add`). | <https://doc.rust-lang.org/std/vec/struct.Vec.html#guarantees>; `Arc::clone` source: <https://doc.rust-lang.org/src/alloc/sync.rs.html> (`strong.fetch_add(1, Relaxed)`) |
| 7 | "~10 reallocs: 4,8,16,... doubling growth"; "from ~10 allocations to 1"; "`Vec::new` is lazy" | Measured: 9 allocator calls (1 `alloc` + 8 `realloc`) for 1000 pushes of `i32` on Rust 1.100, 1 with `with_capacity`; growth strategy marked as not guaranteed | Counted on the Playground with a wrapping `GlobalAlloc` |
| 8 | "replaces the system allocator process-wide"; "one per binary" | "replaces the default allocator"; "at most one in the whole crate graph" | <https://doc.rust-lang.org/std/alloc/index.html> ("can only be used once in a crate or its recursive dependencies"; "the default global allocator is unspecified") |
| 9 | `mimalloc = { version = "0.1", default-features = false }`; comment "thread-local heaps, low fragmentation" | `mimalloc = "0.1"` (the form in the crate docs); comment says what the line does | <https://docs.rs/mimalloc/latest/mimalloc/> (0.1.52) |
| 10 | Allocator table: "Best general latency profile, small footprint", "Arena contention at high thread counts, worse tails", "Excellent fragmentation behavior", "Larger RSS baseline", "Less common in production Rust" | Replaced by what each crate's documentation states (features, design points) and a sentence that the choice needs a benchmark | <https://docs.rs/mimalloc/latest/mimalloc/>; <https://docs.rs/crate/tikv-jemallocator/latest/features>; <https://docs.rs/snmalloc-rs/latest/snmalloc_rs/> |
| 11 | `snmalloc` | crate name `snmalloc-rs` | docs.rs |
| 12 | `typed-arena` "runs `Drop`"; `slab` "Stable `usize` keys into a `Vec` with a free list"; `slotmap` "(index, generation); removal bumps the slot's generation" | Worded as the crates document: values destroyed with the arena; pre-allocated storage returning a key; a version per slot and per key | <https://docs.rs/typed-arena/latest/typed_arena/>; <https://docs.rs/slab/latest/slab/>; <https://docs.rs/slotmap/latest/slotmap/> |
| 13 | Arena "Steady state is zero syscalls, zero frees" | What `Bump::reset` documents: keeps one chunk, returns the others; no allocator calls once that chunk is large enough | <https://docs.rs/bumpalo/3.20.3/bumpalo/struct.Bump.html#method.reset> |
| 14 | `ArrayVec`: "push fails past N" | "`try_push` returns an error and `push` panics" | <https://docs.rs/arrayvec/0.7.8/arrayvec/struct.ArrayVec.html>; run |
| 15 | "8 MiB default, 2 MiB for spawned threads"; "Main thread stack is typically 8 MiB" | std's statement: 2 MiB on tier-1 platforms, subject to change; main thread's stack is not determined by Rust; `RUST_MIN_STACK` added | <https://doc.rust-lang.org/std/thread/index.html#stack-size> |
| 16 | "costs 64 MiB of inline space" (10^6 × 64 bytes) | "at least 64 MB" | arithmetic |
| 17 | `CachePadded` "pads to a full cache line"; code block lacked the `AtomicUsize` import | 128-byte alignment on x86-64/AArch64 stated; import added | <https://docs.rs/crossbeam-utils/0.8.23/crossbeam_utils/struct.CachePadded.html>; measured `align_of == 128` |
| 18 | "throughput collapses"; "the pattern autovectorizes"; "nesting them multiplies" | "throughput drops"; "the compiler can vectorize"; "sizes add up through nesting" | no source for the stronger wording |

### Checked and found correct

- `repr(C)` layout arithmetic (24 bytes) and `size_of` in the prelude since 1.80 (RELEASES.md).
- `dhat::Alloc`, `dhat::Profiler::new_heap()`, `dhat-heap.json`, the DHAT viewer (dhat 0.3.3 docs).
- `bumpalo` does not run `Drop`; `Bump::reset(&mut self)` (run under Miri).
- `SmallVec` inline storage and spill; `Bytes` clones share storage; `Cow` borrows until it must own.
- `#[global_allocator]` syntax; `perf c2c` (man page); `Builder::stack_size`.
- A future is at least as large as a buffer it holds across an `await` (measured with `size_of_val`).

### Compile, Clippy, Miri

| Block | Build | Clippy | Miri |
|---|---|---|---|
| Layout example (`Order`) | pass, output as published | clean | - |
| dhat example | **not compiled**: dhat is not on the Playground. The body without the two dhat lines compiles and is Clippy-clean. Marked in the text. | - | - |
| mimalloc example | **not compiled**: mimalloc is not on the Playground. Marked in the text. | - | - |
| `CachePadded` `Queue` (with its import) | pass | clean | - |
| Harness for the `repr(C, packed)` + `&raw const` + `read_unaligned` advice | pass | - | pass |

### Left as the author wrote it

The AoS/SoA diagram and its arithmetic (8 of 24 bytes), hot/cold splitting, the "allocations per
operation is a design parameter" rule: reasoning and advice.

---

## 6. `compiler-and-codegen.md` (Domain 7) — full

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | **Wrong on the current compiler:** bounds-check block labelled `for i in 0..n { sum += v[i]; }` "slow ... one cmp+branch per element" | For that loop rustc 1.100 hoists the check and vectorizes; the "slow" label was false. Block replaced by three complete functions whose loop writes to an output slice, where the difference is real: indexed (checks stay in the scalar tail loop), resliced (three checks before the loop, none inside), zipped iterators (no check). Text says the comments describe rustc 1.100 / x86-64 / `opt-level=3` and warns not to generalize. | Assembly read on Compiler Explorer (`r11000`, `-C opt-level=3`) for both the old and the new code |
| 2 | **Wrong:** "`panic = "unwind"` is required if any FFI boundary must not see an unwind" | Unwind is needed for `catch_unwind` and for `extern "C-unwind"` (1.71); a panic reaching plain `extern "C"` aborts under either setting (1.81); Cargo ignores `panic` for tests, benches, build scripts and proc macros | <https://doc.rust-lang.org/cargo/reference/profiles.html#panic>; RELEASES.md 1.71 and 1.81; <https://docs.rs/tokio/1.54.1/tokio/task/struct.JoinHandle.html> (panics caught) |
| 3 | "`panic = "abort"` removes landing pads and unwind tables" | "unwind tables" dropped: rustc has a separate `-C force-unwind-tables` and targets differ. "better inlining in some cases" and "the throughput difference is usually small" removed (no source). | <https://doc.rust-lang.org/rustc/codegen-options/index.html#force-unwind-tables> |
| 4 | "No attribute: ... across crates only if the function is generic or `#[inline]`, or LTO is on" | Adds automatic cross-crate inlining of small functions (1.75) | RELEASES.md 1.75 ("Automatically enable cross-crate inlining for small functions"). Observed: a small `pub fn` in a lib crate has no symbol in the output unless marked `#[inline(never)]`. |
| 5 | `#[inline(always)]`: "strong hint; overrides cost heuristics"; "exploding I-cache footprint" | "stronger hint"; the Reference's statement that every form may be ignored | <https://doc.rust-lang.org/reference/attributes/codegen.html#the-inline-attribute> |
| 6 | "Typical outcome on a latency-sensitive service: 5–15% throughput ...; build time doubles or worse"; "`lto = "thin"` recovers most of the benefit at a fraction of the link time and is the right default for CI" | Figures removed. States the documented defaults (16 release, 256 dev), that `lto = false` means thin local LTO, and quotes the books' own wording on thin versus fat | <https://doc.rust-lang.org/cargo/reference/profiles.html#lto>; <https://doc.rust-lang.org/rustc/codegen-options/index.html#codegen-units> |
| 7 | PGO "Typical gain 5–15% on branchy code, near zero on memory-bound loops"; BOLT "another few percent, mainly by reducing I-TLB and I-cache misses"; "an unrepresentative one makes things worse" | Figures removed; BOLT described as its README does; added the `llvm-tools-preview` note and that the commands are the user's to run | <https://doc.rust-lang.org/rustc/profile-guided-optimization.html>; <https://github.com/llvm/llvm-project/blob/main/bolt/README.md> |
| 8 | `cargo asm --release --lib ...` | `cargo asm --lib ...` (release is its default); named the three external tools and that installing them is the user's step | <https://github.com/pacak/cargo-show-asm>; <https://github.com/dtolnay/cargo-llvm-lines>; <https://github.com/RazrFalcon/cargo-bloat> |
| 9 | "MIR is where `unsafe` semantics and drop elaboration are decided" | Removed (not supported by the dev guide overview as worded); replaced with "MIR is also what Miri interprets" | <https://rustc-dev-guide.rust-lang.org/overview.html> |
| 10 | "Rust emits LLVM `noalias` for `&mut` parameters, which is information C compilers almost never have"; "often makes it slower" | Grounded in the Reference's aliasing rule and the 1.54 release note; "can remove optimizations" | <https://doc.rust-lang.org/reference/behavior-considered-undefined.html>; RELEASES.md 1.54 |
| 11 | const fn comments: "for loops are not (yet)", "lands in .rodata", "zero startup cost" | Version-tagged (still rejected on 1.100: E0658); section name and "zero cost" wording replaced by what is certain | Compiled: `for` in a `const fn` fails on stable 1.100 |
| 12 | "Proc macros run at compile time in a separate compilation of your macro crate"; "a common cause of slow builds"; `-Zself-profile` unlabelled | Reworded; `-Zself-profile` labelled nightly-only | <https://doc.rust-lang.org/nightly/unstable-book/compiler-flags/self-profile.html>; <https://doc.rust-lang.org/cargo/reference/timings.html> |
| 13 | "dev should use `lto = false`, `codegen-units = 256`, `opt-level = 0`" | says these are the dev defaults | Cargo book, default profiles |
| 14 | "`-C target-cpu=native` unlocks AVX-512/BMI2 on the build host and produces a binary that faults elsewhere" | enables whatever the host has; the binary can fault on a CPU without it | <https://doc.rust-lang.org/rustc/codegen-options/index.html#target-cpu> |
| 15 | Runtime-dispatch block was a fragment with undefined functions; comment "one check at startup, cached in a fn pointer" described code that was not there | Complete, compiled functions (safe `#[target_feature]` fn, Rust 1.86+); comments describe the code shown | Compiled; RELEASES.md 1.86; <https://doc.rust-lang.org/std/arch/macro.is_x86_feature_detected.html> |

### Checked and found correct

- Pipeline AST, HIR, THIR, MIR, LLVM IR; borrow checking on MIR; monomorphization at code generation
  (rustc dev guide overview).
- `RUSTFLAGS="--emit=llvm-ir"` (rustc book, `--emit`); `cargo build --timings`.
- PGO commands: `-Cprofile-generate=<dir>`, `llvm-profdata merge -o <file> <dir>`, `-Cprofile-use=<file>`
  (rustc book, PGO chapter).
- `[profile.dev.package."*"] opt-level = 3` (Cargo book, overrides).
- `#[cold]`, `#[inline(never)]` semantics as hints (Reference).
- `const fn` table: compiles, `TABLE[1] == 0x77073096` (the standard CRC-32 value).

### Compile, Clippy, Miri

| Block | Build | Clippy | Miri |
|---|---|---|---|
| Bounds-check functions (3) | pass, run | clean | pass |
| `crc_table` / `TABLE` | pass, run | clean | pass |
| Runtime dispatch (`sum`, has `unsafe`) | pass, run | clean | pass (Miri takes the scalar branch, so the `unsafe` call itself is exercised only in the normal run) |

### Left as the author wrote it

"Almost every 'why didn't it optimize' question resolves to an LLVM inlining or aliasing decision", the
`#[inline]` + `#[cold]` pairing advice, the triage order: judgement.

---

## 7. `schedulers-and-os.md` (Domain 6) — full for the Rust and crate claims, spot for the kernel tooling

Every statement about Rust, Cargo and the named crates was checked. Kernel and tool statements were
checked against kernel.org documentation and the man pages where listed below; the "symptom to tool"
table was checked only for the existence and purpose of each command.

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | **Wrong:** "`available_parallelism` ... is the right source rather than `num_cpus::get()` returning host cores"; builder comment "never rely on the default here" | `num_cpus::get()` (1.17) also checks affinity and cgroups, and tokio's default worker count comes from `available_parallelism` (or `TOKIO_WORKER_THREADS`). The text now says the default is already quota-aware and when to set the count yourself. | <https://docs.rs/num_cpus/latest/num_cpus/fn.get.html>; <https://docs.rs/tokio/1.54.1/tokio/runtime/struct.Builder.html#method.worker_threads>; <https://doc.rust-lang.org/std/thread/fn.available_parallelism.html> |
| 2 | "`available_parallelism` ... honors cgroup cpu.max and affinity" (unqualified) | "when it can query them"; points at the documented over/undercount cases | std docs, same page |
| 3 | "Modern kernels (6.6+) use EEVDF in place of CFS" | "Linux began moving from CFS to EEVDF in kernel 6.6" | <https://docs.kernel.org/scheduler/sched-eevdf.html> |
| 4 | "`cpu.max` sets quota per 100 ms period ... a hard stop of up to 100 ms" | Format `$MAX $PERIOD`, default period 100000 µs; "throttled"; arithmetic of the 32-thread example spelled out | <https://docs.kernel.org/admin-guide/cgroup-v2.html> (`cpu.max`, `cpu.stat`) |
| 5 | "the single most common cause of inexplicable p99/p999 spikes in containerized Rust services" | "a cause of ... spikes ... that application profiles do not show" (the ranking had no source) | brief rule 3 |
| 6 | "quantum in the ms range" | removed | no source |
| 7 | `.expect("runtime build")` | an `expect` message that states why it should hold, as `.claude/rules/error-handling.md` asks; Cargo line for tokio added | kit rule |
| 8 | Pinning example: fragment with `cores[3]` (panics on a machine with fewer than four cores), ignored the `bool` from `set_for_current`, two `expect`s | A function returning `io::Result<JoinHandle<()>>`, `ids.get(3)`, result of the pin checked. Marked not compiled (crate not on the Playground); compiled against a stub with the documented signatures. | <https://docs.rs/core_affinity/latest/core_affinity/> (0.8.3) |
| 9 | "remote-node access costs roughly 1.5–2× local latency"; `perf stat -e node-load-misses` | Figure removed; `numactl --hardware` and `numastat` (both documented) | <https://man7.org/linux/man-pages/man8/numastat.8.html>, <https://man7.org/linux/man-pages/man8/numactl.8.html> |
| 10 | `rustix`: "direct syscalls, no libc allocation in the path. Preferred for new code"; `nix`: "broader coverage, more mature" | What the READMEs state: configurable backends, `linux_raw` default on Linux, `std` feature can be disabled; nix wraps `libc`. Preference and maturity claims removed. | <https://github.com/bytecodealliance/rustix/blob/main/README.md>; <https://docs.rs/nix/latest/nix/> |
| 11 | "Syscall cost is roughly 50–100 ns ..."; "under a few µs" | Figures removed; how to measure (`strace -c`, `perf trace -s`) | man pages |
| 12 | SQPOLL: "the application makes no syscalls at all in steady state" | true only while the kernel thread is awake; after `sq_thread_idle` it needs `io_uring_enter` | <https://man7.org/linux/man-pages/man2/io_uring_setup.2.html> |
| 13 | mmap: "mutation of a file another process has mapped is a data race"; "an unbounded stall" | As memmap2 documents: modifying the underlying file, in or out of process, is UB, hence the `unsafe` constructors; "unpredictable length"; `MmapOptions::populate` named | <https://docs.rs/memmap2/0.9.12/memmap2/struct.Mmap.html>, <https://docs.rs/memmap2/0.9.12/memmap2/struct.MmapOptions.html#method.populate> |
| 14 | "leave SIGKILL alone because it cannot be caught" | SIGKILL and SIGSTOP cannot be caught, blocked or ignored | <https://man7.org/linux/man-pages/man7/signal.7.html> |
| 15 | aya: "Requires `CAP_BPF`/`CAP_SYS_ADMIN` and a matching kernel BTF"; "exactly where unexplained tail latency lives" | `CAP_BPF` since Linux 5.8 (more depending on program type); BTF used where the kernel provides it | <https://man7.org/linux/man-pages/man7/capabilities.7.html>; <https://github.com/aya-rs/aya/blob/main/README.md> |
| 16 | "`-Z build-std` on nightly"; "Rust-for-Linux ... a kernel crate providing the allocator and primitives" | `-Z build-std` is a Cargo flag, nightly-only; kernel Rust links `core` but not `std` | <https://doc.rust-lang.org/cargo/reference/unstable.html#build-std>; <https://docs.kernel.org/rust/general-information.html> |
| 17 | `SCHED_FIFO` "needs `CAP_SYS_NICE`"; `nohz_full` "Removes the timer tick"; `mlockall` "No page faults from swap"; THP "no THP compaction stalls" | `CAP_SYS_NICE` or an `RLIMIT_RTPRIO` allowance; tick stopped "whenever possible"; reworded to what the man pages say | <https://man7.org/linux/man-pages/man7/sched.7.html>; <https://docs.kernel.org/admin-guide/kernel-parameters.html>; <https://man7.org/linux/man-pages/man2/mlock.2.html> |
| 18 | `perf stat -e page-faults,minor-faults` "Faulting behavior, THP compaction" | `perf stat -e page-faults`; other software counters via `perf list sw` | man pages (only `page-faults` appears verbatim) |
| 19 | No note that these are host-level, privileged actions | One closing paragraph: describe the command, the user runs it | kit safety rules |
| 20 | "seccomp profiles block it" | adds the documented example: Docker's default profile | <https://docs.docker.com/engine/security/seccomp/> |

### Checked and found correct

- `cpu.stat` fields `nr_throttled`, `throttled_usec` (cgroup v2 docs).
- `isolcpus=`, `nohz_full=` boot parameters; `sched_setaffinity`; `mlockall(MCL_CURRENT|MCL_FUTURE)`.
- A runaway `SCHED_FIFO`/`SCHED_RR` thread can block all other threads on its CPU (sched(7)).
- `IORING_SETUP_SQPOLL`, registered buffers and files (io_uring man pages); crates `io-uring`,
  `tokio-uring`, `glommio`, `monoio` exist.
- Signal handlers are limited to async-signal-safe functions (signal-safety(7)); signal-hook's flag
  approach; `tokio::signal`.
- `perf sched latency`, `strace -c -f`, `perf trace`, `perf c2c` exist and do what the table says.
- `core` / `alloc` / `std` layering; `#[global_allocator]` needed for `alloc`.

### Not verified (left, low risk, or marked)

- "epoll: 3+ syscalls per operation" is a simplification of the readiness model; left as an illustration.
- IRQ affinity and `irqbalance` rows: not looked up.
- The `SCHED_FIFO` "watchdog" advice: advice.

### Compile, Clippy, Miri

| Block | Build | Clippy |
|---|---|---|
| Runtime builder with `worker_threads` | pass, runs | clean |
| Pinning example | **not compiled** against the real crate (not on the Playground); compiles and is Clippy-clean against a stub with the documented signatures | clean |
| `no_std` header (as the top of a lib crate, with one item using the imports) | pass | clean |

---

## 8. `code-style-and-doctrine.md` — full for flags, profile keys, lints and code; the style doctrine itself is the author's and was not judged

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | **Wrong:** `debug = 1  # line tables only` | `debug = "line-tables-only"` (Cargo 1.71+). `1` is `"limited"`, which emits more than line tables. | <https://doc.rust-lang.org/cargo/reference/profiles.html#debug> |
| 2 | Worked example: `let _ = write!(out, "tick={t}\n");` (Clippy `write_with_newline`, and a silently dropped `Result`, which `.claude/rules/error-handling.md` forbids without a reason) | `writeln!(out, "tick={t}")?;` with `render_into` and `main` returning `fmt::Result` | Clippy 0.1.100 output; kit rule |
| 3 | `cargo test --all` | `cargo test --workspace --all-features` | <https://doc.rust-lang.org/cargo/commands/cargo-test.html> ("`--all`: Deprecated alias for `--workspace`") |
| 4 | ThreadSanitizer command without `-Zbuild-std` | `-Zbuild-std` added and explained; both nightly commands labelled | <https://doc.rust-lang.org/beta/unstable-book/compiler-flags/sanitizer.html#threadsanitizer> |
| 5 | Flag row `-C llvm-args=-inline-threshold=...` "Tunes inlining aggression" | **Removed as unverifiable.** The rustc book documents `-C llvm-args` only as a pass-through, and `-C inline-threshold` is a deprecated no-op since 1.81; the LLVM-internal option could not be confirmed from a primary source. | RELEASES.md 1.81; <https://doc.rust-lang.org/rustc/codegen-options/index.html#llvm-args> |
| 6 | "`perf --call-graph fp`" | `perf record --call-graph fp` | <https://man7.org/linux/man-pages/man1/perf-record.1.html> |
| 7 | `-Z build-std=core,alloc` "Rebuilds std for a custom target" | a Cargo flag that builds the standard library crates from source; nightly only | <https://doc.rust-lang.org/cargo/reference/unstable.html#build-std> |
| 8 | "PGO step 2; 5–15% typical on branchy code"; "`-C target-cpu=native` Enables the host's ISA (AVX-512, BMI2)" | "measure the result"; "every instruction-set extension of the build host" | brief rule 5; rustc book `target-cpu` |
| 9 | Comment examples with invented figures: "~20 cycles uncontended, ~100+ under cross-socket contention", "under 200ns", "beats log2(n) reallocs", "~2M/s at peak open" | The "number" example is now a measured one with its method (9 allocator calls versus 1, counted on Rust 1.100) and the doctrine says an unmeasured number does not go in a comment; the others lost their figures | measured on the Playground (see section 5, row 7) |
| 10 | Cost note: "`n + 1` allocations and `n` frees per call"; "At 2M ticks/s with a ~25 ns malloc/free pair, that is ~50 ms/s of CPU returned"; "multi-microsecond outliers" | `n + 1` allocations confirmed by counting (9 for 8 items); frees corrected; timing arithmetic removed | counted with a wrapping `GlobalAlloc` |
| 11 | "single write syscall"; "one allocation for the process lifetime"; "u64 is Copy so *t is free" | Comments say only what the code guarantees | not verifiable as stated |
| 12 | Profile comments: `lto = "fat"` "whole-program inlining"; `panic = "abort"` "forbidden if you catch_unwind or use FFI unwinding"; `[profile.bench] inherits = "release"` unexplained | Worded from the Cargo book; noted that bench already inherits release; added that profile changes are their own proposal, that Cargo reads profiles only from the workspace root and ignores `panic` for tests and benches | <https://doc.rust-lang.org/cargo/reference/profiles.html> |
| 13 | Lint block comments; no mention that members must opt in | `unsafe_op_in_unsafe_fn` is warn-by-default in edition 2024; `undocumented_unsafe_blocks` is a restriction lint; `[lints] workspace = true` per member; pointer to foundation 1 | <https://doc.rust-lang.org/edition-guide/rust-2024/unsafe-op-in-unsafe-fn.html>; <https://rust-lang.github.io/rust-clippy/stable/index.html#undocumented_unsafe_blocks> |
| 14 | "Miri does not run FFI or most syscalls"; loom "exploring interleavings exhaustively under a bounded model" | Miri's own wording (no access to most platform APIs or FFI), plus "only on the paths the tests execute"; loom worded as its docs do | <https://github.com/rust-lang/miri/blob/master/README.md>; <https://docs.rs/loom/latest/loom/> |
| 15 | `benches/` and `fuzz/` shown at a workspace root as if Cargo built them there | Marked as member crates of their own (a `benches` directory belongs to a package) | <https://doc.rust-lang.org/cargo/reference/cargo-targets.html#benchmarks> |
| 16 | The doctrine ("every line carries a comment") contradicts the kit's comment rule if applied to repository code | A scope paragraph at the top: the doctrine is for explanatory snippets; repository code follows `.claude/braniac/BRANIAC.md` and `.claude/rules/`. The tool loop now points to BRANIAC.md's commands. **Maintainer decision, see the end of this log.** | kit consistency |

### Checked and found correct

- `edition = "2024"` stable since 1.85 (RELEASES.md); `rust-version` key; `opt-level`, `lto`,
  `codegen-units`, `panic`, `overflow-checks`, `inherits` keys and the release defaults (Cargo book).
- `-C target-cpu=native`, `-C target-feature=+avx2`, `-C force-frame-pointers=yes`,
  `-C profile-generate`, `-C profile-use` (rustc book).
- `missing_docs` (rustc lint), `cargo fmt --all`, `cargo +nightly miri test`.
- Layout diagram arithmetic (24 bytes; two orders per 64-byte line, the third straddles).
- `valgrind --tool=dhat` and its "Total: ... blocks" line (Valgrind manual).

### Compile, Clippy, Miri

| Block | Build | Clippy |
|---|---|---|
| Two `Vec::with_capacity` comment examples (fragments, wrapped) | pass | clean |
| `}  // guard drops here` | one-line fragment, not compilable on its own | - |
| Naive `render` (fragment, wrapped) | pass | clean |
| Optimized `render_into` + `main` | pass, output as published | clean |

No `unsafe`, no Miri run.

---

## 9. `SKILL.md` (new)

Written from scratch: YAML header (`name`, `description`), how to use the skill, a table of the 16
references with their real file names, working rules that point to `.claude/braniac/BRANIAC.md` and the
four rule files, and "Related skills" naming `rust-idioms`. No code, so nothing to compile.

## Totals

- Corrections logged: 20 + 15 + 14 + 15 + 18 + 15 + 20 + 16 = 133 rows across eight files.
- Rust blocks in the eight files after review: 24. Compiled as published (alone or wrapped): 19.
  Not compilable here and marked in the text: 4 (loom test, dhat, mimalloc, core_affinity: crates not on
  the Playground; three of them were compiled in a reduced or stubbed form). One is a one-line
  comment-placement fragment.
- Clippy: clean on every compiled block. Findings fixed: `write_with_newline` (doctrine), a
  `dead_code` warning (memory).
- Miri: SPSC queue (two threads), its loom-shaped test body, the `repr(C, packed)` harness, and the
  three compiler-file blocks: all pass.

## Left "unconfirmed" or unverified in the published text

- `schedulers-and-os.md`: the "3+ syscalls per operation" epoll illustration, the IRQ-affinity and
  `irqbalance` rows. Not marked in the text; listed here.
- Four code blocks carry a "Not compiled for this page" line (see Totals).
- Judgement statements ("rarely the bottleneck", "the usual culprit", ordering advice) were left as
  the author's voice wherever they do not assert a checkable fact.

## For the maintainer to decide

1. **Comment doctrine versus the kit's comment rule.** `code-style-and-doctrine.md` asks for a
   comment on every line; `BRANIAC.md` says a comment states why and does not restate code. I scoped
   the doctrine to explanatory snippets (one paragraph in the file, one bullet in `SKILL.md`). If the
   doctrine is meant for repository code too, the two must be reconciled.
2. **Cost tables without numbers.** Domains 1, 2, 3 and 4 had timing columns; they now describe
   mechanisms. If figures are wanted, they need a benchmark with its method and hardware stated.
3. **The SPSC queue grew** (handles, constructor, `Drop`) because the original API was unsound. It is
   now about 80 lines. A shorter alternative is to keep `push`/`pop` on the queue as `unsafe fn` with
   a `# Safety` section, but that contradicts foundation 1 (safe API around unsafe).
4. **Crate versions** named in the files (`dhat 0.3`, `mimalloc 0.1`, `core_affinity 0.8`,
   `loom 0.7`, `crossbeam-utils 0.8`, tokio 1.54 behaviour) should be re-checked when the kit is
   updated; the tokio scheduler numbers (256, 128, steal-half) are documented as implementation
   behaviour "at the time of writing".
5. `rust-idioms/SKILL.md` did not exist when this was written; `SKILL.md` links to it as instructed.

---

## Round 3 (2026-11-26)

Scope: the same eight files and `SKILL.md`, plus a new `NOTICE.md`. Every entry of "Left unconfirmed
or unverified", "Not verified", "Not compiled for this page" and "For the maintainer to decide"
above is closed here. Sources were fetched on 2026-11-26.

### Method in this round

- Rust Playground, stable 1.100.0, edition 2024, Clippy 0.1.100; Miri on its nightly
  (1.102.0-nightly). Playground crates used: crossbeam-utils 0.8.23, tokio 1.54.1, hdrhistogram 7.6.0,
  tower 0.5.3, tower-http 0.6.11, rayon 1.12.0.
- Compiler Explorer, `r11000` (rustc 1.100.0), `-C opt-level=3`, x86-64.
- The Playground's crate list was fetched again: `loom`, `dhat`, `mimalloc`, `core_affinity`,
  `criterion`, `proptest`, `libfuzzer-sys`, `tonic`, `kube` are still not on it.
- PDFs were fetched and converted with `pdftotext`: the Intel 64 and IA-32 Architectures Optimization
  Reference Manual (document 248966-051US, October 2026), Agner Fog's "Instruction tables"
  (2025-09-20) and "The microarchitecture of Intel, AMD, and VIA CPUs" (2026-05-23), and Jeff Dean's
  LADIS 2009 keynote slides.

### 1. `license:` header line

None present in `SKILL.md` (header: `name`, `description`). Nothing to remove.

### 2. Items left unverified in round 2, now verified

| Item | Result | Source |
|---|---|---|
| `schedulers-and-os.md`: "epoll: 3+ syscalls per operation" | **Corrected.** One `epoll_wait` returns up to `maxevents` ready descriptors; each then needs at least one `read` or `write` call (edge-triggered: until `EAGAIN`). The diagram and a sentence now say this; the io_uring line says completions are read from the shared ring. | <https://man7.org/linux/man-pages/man7/epoll.7.html>; <https://man7.org/linux/man-pages/man2/epoll_wait.2.html>; <https://man7.org/linux/man-pages/man7/io_uring.7.html> |
| IRQ affinity row | Verified and made concrete: `/proc/irq/<n>/smp_affinity` and `smp_affinity_list` give the CPUs allowed for an interrupt; a controller without affinity support keeps the default; `irqaffinity=` sets the default mask at boot. | <https://docs.kernel.org/core-api/irq/irq-affinity.html>; <https://docs.kernel.org/admin-guide/kernel-parameters.html> |
| `irqbalance` rows | Verified: irqbalance distributes hardware interrupts across processors; by default it skips isolated (`isolcpus=`) and adaptive-tick (`nohz_full=`) CPUs; `IRQBALANCE_BANNED_CPULIST` names others (`IRQBALANCE_BANNED_CPUS` is being retired). The diagnostic row "`irqbalance` state" was replaced by reading `/proc/interrupts` twice. | irqbalance(1), <https://github.com/Irqbalance/irqbalance/blob/master/irqbalance.1>; <https://man7.org/linux/man-pages/man5/proc_interrupts.5.html> |
| Kernel tooling that had a spot check | Each command re-read in its man page: `perf sched record` / `perf sched latency` ("per task scheduling latencies"; the row now names both steps), `strace -c` (`--summary-only`) and `-f`, `perf trace` ("strace inspired tool", `-s` summary), `perf c2c record/report`, `perf lock record/report/contention`, `perf stat -d` ("L1 and LLC data cache"; `-d -d` adds the TLB events), `numastat` (`numa_hit`, `numa_miss`), `taskset -c`. The `perf c2c` rows no longer claim "the exact line and the two instructions". | man7.org pages `perf-sched(1)`, `strace(1)`, `perf-trace(1)`, `perf-c2c(1)`, `perf-lock(1)`, `perf-stat(1)`, `numastat(8)`, `taskset(1)` |
| `nohz_full`, `rcu_nocbs`, `isolcpus`, `idle=poll`, governor, THP | Verified for the jitter list in `low-latency-and-tail.md` (part 2): `nohz_full` CPUs "will have their RCU callbacks offloaded, just as if they had also been called out in the `rcu_nocbs=` boot parameter"; `idle=poll` "will make the CPUs eat a lot more power"; `scaling_governor` value `performance`; `/sys/kernel/mm/transparent_hugepage/enabled` takes `always`, `madvise`, `never`. | kernel-parameters; <https://docs.kernel.org/admin-guide/pm/cpufreq.html>; <https://docs.kernel.org/admin-guide/mm/transhuge.html> |
| The `SCHED_FIFO` watchdog advice | Left as advice; the fact under it (`CAP_SYS_NICE` or an `RLIMIT_RTPRIO` allowance) re-read in sched(7). | <https://man7.org/linux/man-pages/man7/sched.7.html> |
| Crate versions named in the eight files | Re-checked on crates.io today: dhat 0.3.3, mimalloc 0.1.52, core_affinity 0.8.3, loom 0.7.3, crossbeam-utils 0.8.23, tokio 1.54.1, tokio-util 0.7.20, bumpalo 3.20.4 (was 3.20.3: a patch release), smallvec 1.16.6, arrayvec 0.7.8, bytes 1.12.2, parking_lot 0.13.0 (a new minor since round 2; the file names no parking_lot version), arc-swap 1.9.5, haphazard 0.1.8, tikv-jemallocator 0.7.0, snmalloc-rs 0.7.6, memmap2 0.9.12, rustix 1.1.6, nix 0.32.0, io-uring 0.7.16, tokio-uring 0.5.0, glommio 0.9.0, monoio 0.2.4, signal-hook 0.4.6, aya 0.16.0, num_cpus 1.17.0. Every major (or 0.x minor) version named in the text is still the current one. | crates.io API, 2026-11-26 |

### 3. Tables of numbers: sourced or replaced

The maintainer's rule: a figure stays only with a source, the hardware and the year, and the way to
measure it. Figures used, each read in the source today:

| Figure | Source |
|---|---|
| L1 data cache load: 4 cycles at best (Skylake Client, 32 KB), 5 (Ice Lake Client, 48 KB); L2: 12 and 13 cycles; L3: 44 cycles (Skylake Client) | Intel Optimization Reference Manual 248966-051US (October 2026), table 2-16 "Cache Parameters of the Skylake Client Microarchitecture" and table 2-9 (Ice Lake Client) |
| `PAUSE`: about 10 cycles before Skylake, up to 140 cycles on Skylake Client | Same manual, section 2.7.4 |
| Branch misprediction "about 20 cycles" | Same manual, section 22.5.6.1 |
| Branch misprediction: 15 to 20 clock cycles (Haswell, Broadwell, Skylake); about 18 (Zen 1 to 3); 15 to 18 (Zen 4); 15 to 25 (Zen 5) | Agner Fog, "The microarchitecture of Intel, AMD, and VIA CPUs", 2026-05-23, sections 3.8 and 3.13 |
| `lock add` / `lock xadd` with a memory operand: 18 (Skylake, Skylake-X); about 8 (Zen 3, Zen 4) | Agner Fog, "Instruction tables", 2025-09-20, the Skylake, Skylake-X, Zen 3 and Zen 4 tables |
| L1 reference 0.5 ns, mutex lock/unlock 25 ns, main memory reference 100 ns, 2 KB over 1 Gbps 20 µs, datacenter round trip 0.5 ms, disk seek 10 ms, CA-Netherlands-CA 150 ms | Jeff Dean, LADIS 2009 keynote, slide "Numbers Everyone Should Know" (<https://www.cs.cornell.edu/projects/ladis2009/talks/dean-keynote-ladis2009.pdf>). Stated in the text as 2009 orders of magnitude with no machine named. |

| File | Table | What was done |
|---|---|---|
| `ownership-and-lifetimes.md` (Domain 1) | Interior mutability, ranked by cost | Table kept as mechanisms. A paragraph adds the two sourced figures (atomic read-modify-write, mutex) and says that no primary source times `Cell`/`RefCell`; method: the criterion benchmark of `performance-tuning.md` and `cargo asm`. |
| `traits-and-type-system.md` (Domain 2) | Dispatch | Table kept. A paragraph adds what is citable (no allocation: counted; one extra load; a mispredicted indirect call costs a branch misprediction) and that no source gives a figure for lost inlining; method: paired criterion benchmarks, `perf stat -e branches,branch-misses`, `cargo asm`. |
| `memory-and-allocation.md` (Domain 3) | Allocation cost model | Mechanism table kept; a second table gives the sourced figures (cache levels, main memory, `Arc` count update) and says the allocator fast and slow paths have no citable figure; a "How to measure" list (counts, criterion, `perf stat -d`, tail histogram). |
| `concurrency-and-memory-model.md` (Domain 4) | Locks; atomics | New table "What an atomic operation costs" with sources; the locks table keeps mechanisms, with the one dated figure referenced and the method (`perf lock`, `perf stat -e context-switches`, criterion under real contention). |

The measuring method is one criterion file in `performance-tuning.md` (part 2 log) with benchmarks for
`fetch_add`, an uncontended `Mutex`, `Arc::clone` and `Box::new`.

### 4. Comment doctrine resolved in favour of the kit's rule

`BRANIAC.md`: a comment says why and does not restate the code. Decision applied:

- `code-style-and-doctrine.md`, section 1 rewritten: "Every line carries an inline `//` comment" is
  gone. The section now states the kit's rule, keeps the kinds of content a comment may carry
  (alternative that lost, measured number, invariant, outside constraint, what the reader cannot see),
  puts comments on their own line above the code, and limits the closing-brace comment to the case
  where the drop position is the point. The scope paragraph at the top no longer separates snippets
  from repository code. The bullet in `SKILL.md` says the same.
- The worked example (`render`, `render_into`) lost its per-line comments; two "why" comments remain.
  Its cost note now gives counted numbers: 4 allocator calls for three ticks (naive), 0 (optimized),
  counted with a wrapping `GlobalAlloc` on the Playground.
- Every Rust block in the eight files was rewritten the same way (and the six part 2 files, see
  that log). Restating comments were deleted; comments that carry a reason were moved above their
  line; `// SAFETY:` comments were kept and, on `unsafe impl GlobalAlloc`, added.

Re-run after the edit (stable 1.100, Clippy; Miri where there is `unsafe`):

| File | Blocks | Build/run | Clippy | Miri |
|---|---|---|---|---|
| `code-style-and-doctrine.md` | 5 (two one-line fragments, wrapped; `render`; `render_into` + `main`; one brace fragment that cannot compile alone) | pass, output as published | clean | - |
| `concurrency-and-memory-model.md` | 3 (see section 6) | pass | clean | pass |
| `memory-and-allocation.md` | 5: layout (`size=16 align=8`), hidden-allocation program (output as published, debug and release), dhat (without the two dhat items), mimalloc (not compiled), `CachePadded` `Queue` (wrapped; `size_of == 256`) | pass | clean | pass (hidden-allocation program) |
| `compiler-and-codegen.md` | 4: hints, bounds checks (now four functions), CRC table (`TABLE[1] == 0x7707_3096`, `TABLE[255] == 0x2D02_EF8D`), runtime dispatch | pass | clean | pass (all four) |
| `schedulers-and-os.md` | 3: runtime builder, pinning (stand-in module), `no_std` header (lib) | pass | clean | - |
| `traits-and-type-system.md` | 5, in one harness with an implementation of each trait | pass | clean | - |
| `async-and-runtimes.md` | 2 (the `select!` fragment wrapped in `#[tokio::main]`; the `Future` declaration was not touched) | pass | clean | - |
| `ownership-and-lifetimes.md` | no Rust blocks | - | - | - |

A Clippy claim drafted for the bounds-check section was removed after the run:
`needless_range_loop` does **not** fire on those indexed loops (they index three slices), so the text
does not say it does.

### 5. Blocks marked "Not compiled for this page"

| Block | Crate version checked today | What was checked | Compiled |
|---|---|---|---|
| dhat (`memory-and-allocation.md`) | dhat 0.3.3 | `dhat::Alloc`, `dhat::Profiler::new_heap()`, `dhat-heap.json`; the documentation's warning that `dhat::Alloc` is slower and for profiling only is now in the text | The program without the two dhat items: pass, Clippy clean. Not with dhat: not on the Playground. |
| mimalloc (`memory-and-allocation.md`) | mimalloc 0.1.52 | The docs.rs page shows exactly `#[global_allocator] static GLOBAL: MiMalloc = MiMalloc;` | Not compilable here. |
| core_affinity (`schedulers-and-os.md`) | core_affinity 0.8.3 | `get_core_ids() -> Option<Vec<CoreId>>`, `set_for_current(core_id: CoreId) -> bool` | Against a stand-in module with those signatures: pass, runs, Clippy clean. |
| loom test (`concurrency-and-memory-model.md`) | loom 0.7.3 | see section 6 | see section 6 |

Each block states the crate version and what was done, next to the code.
Sources: <https://docs.rs/dhat/0.3.3/dhat/>, <https://docs.rs/mimalloc/0.1.52/mimalloc/>,
<https://docs.rs/core_affinity/0.8.3/core_affinity/>, <https://docs.rs/loom/0.7.3/loom/>.

### 6. SPSC queue and its loom model

The split-handle design is kept (one `Producer`, one `Consumer`, `&mut self` methods, private queue).
Changes so that a loom build can instrument it:

- The atomics, `Arc` and a private `Slot<T>` type (an `UnsafeCell<MaybeUninit<T>>` with `unsafe fn put`
  and `unsafe fn take`, each with a `# Safety` section) come from a private `sync` module; the
  `#[cfg(loom)]` twin of that module uses `loom::sync::Arc`, `loom::sync::atomic::AtomicUsize` and
  `loom::cell::UnsafeCell::with_mut`.
- The buffer is built with `std::array::from_fn` (loom's `UnsafeCell::new` is not `const`); `Drop`
  reads the indices with `load` (loom's `AtomicUsize` has `with_mut`, not `get_mut`).
- rustc's `unexpected_cfgs` warning for `cfg(loom)` is documented with the `check-cfg` line that
  silences it (the compiler's own help text gives it).

Verification: the std build was run with two threads (200 `String`s through a queue of 8, five values
left queued for `Drop`, full-queue detection with `N = 2`): pass; Clippy clean; **Miri: pass, no
undefined behavior, no leak.**

The loom test (`spsc_keeps_order_and_loses_nothing`: the producer pushes 1 and tries 2, the consumer
pops before and after the join, and the result must be `[1]` or `[1, 2]` according to whether the
second push was accepted). **Not run under loom: impossible here** (no Rust toolchain on this machine,
loom not on the Playground). Done instead: each call checked against the loom 0.7.3 documentation
(`loom::model`, `loom::thread::spawn`, `loom::sync::Arc`, `AtomicUsize::{new, load, store}`,
`cell::UnsafeCell::{new, with_mut}`, `MAX_THREADS`, `LOOM_MAX_PREEMPTIONS`, the
`RUSTFLAGS="--cfg loom" cargo test --release` command); the loom module and the test compile and are
Clippy clean against a stand-in `loom` module with the documented signatures; the test body ran 50
times with real threads under Miri: pass. The text says all of this next to the test and tells the
reader to run it under loom in the repository.

### 7. Low-latency mandate: content added (overview level)

Checked against Parts I, II and IV of the master guideline, Rust column.

| Topic | Where | Verified by |
|---|---|---|
| Hidden allocations (`Box`, `Vec` growth, `String`, `format!`, `to_string`, `clone`, `collect`, `Arc::new`; `Arc::clone` and `dyn` calls allocate nothing) | `memory-and-allocation.md`, new section with a counting program and its output | Run on the Playground, debug and release, and under Miri. std docs: a `Vec` "will not allocate until elements are pushed"; `clear` "has no effect on the allocated capacity". Rust Performance Book, "Heap Allocations" (`format!`, `clone_from`). |
| Clippy lints for those forms | same section | Clippy lint list for 0.1.100: `unnecessary_to_owned`, `box_collection`, `useless_vec`, `vec_init_then_push`, `slow_vector_initialization` in `perf` (warn); `format_push_string`, `inefficient_to_string`, `format_collect` in `pedantic`; `redundant_clone`, `needless_collect` in `nursery`. <https://rust-lang.github.io/rust-clippy/stable/index.html> |
| `Allocator` trait | `memory-and-allocation.md`, one paragraph | **Stable since Rust 1.100.0** ("Stabilize custom allocators": `std::alloc::Allocator`, `Vec::new_in`, `Vec::with_capacity_in`, `Box::new_in`). Compiled on stable 1.100: `Vec::with_capacity_in(8, System)`, `Box::new_in(7_u8, System)`. RELEASES.md, 1.100.0. |
| Bounds-check elision | `compiler-and-codegen.md`: a fourth variant (`assert!` on the range) | Assembly on Compiler Explorer: three compares and one panic path before the loop, none inside. The other variants re-read: as in round 2. Perf book, "Bounds Checks". |
| `#[cold]` and `std::hint` | `compiler-and-codegen.md`, new section with a stability table and an example | std docs today: `cold_path` 1.95; `likely`/`unlikely` **nightly only** (feature `likely_unlikely`, issue 151619); `select_unpredictable` 1.88; `assert_unchecked` 1.81; `unreachable_unchecked` 1.27; `black_box` 1.66; `spin_loop` 1.49; `prefetch_*` nightly only. Reference: "The cold attribute suggests that the attributed function is unlikely to be called". Assembly: `lookup_unchecked` is one load; `lookup_checked` has the compare and `panic_bounds_check`; `clamp_low` is `cmp` + `cmova`. |
| Release profile (`opt-level`, `lto`, `codegen-units`, `panic`, `debug`, `target-cpu`) | `compiler-and-codegen.md`, section "Release profile for a hot-path binary" (replaces "LTO and codegen-units") | Cargo book, Profiles; rustc book, codegen options (`target-cpu`, `native`); Rust Performance Book, "Build Configuration" (quoted: LTO "10-20% or more", PGO "10% or more", with the note that it names no hardware). |
| PGO with cargo-pgo | `compiler-and-codegen.md` | **Correction:** the manual PGO commands now pass `--target` (the rustc book: it keeps `RUSTFLAGS` away from build scripts) and use absolute paths. cargo-pgo 0.3.0: `cargo pgo info`, `cargo pgo build`, `cargo pgo optimize`, `cargo pgo bolt build/optimize` (README: BOLT support "experimental"). `-Cprofile-sample-use` stable in 1.100 (release notes; rustc book). |
| `CachePadded` | both memory files | docs.rs, crossbeam-utils 0.8.23: N = 128 on x86-64, aarch64 and powerpc64; size is the smallest multiple of N; measured `size_of == 256` for two padded atomics. The text now says to pad only the fields different threads write. |
| Compare-and-swap loops, lock-free and wait-free | `concurrency-and-memory-model.md` | std docs: `compare_exchange_weak` "is allowed to spuriously fail ... which can result in more efficient code on some platforms"; `fetch_update` 1.53, `update` and `try_update` 1.95. |
| Published queues, overview only | `concurrency-and-memory-model.md` | docs.rs: rtrb 0.4.1 ("realtime-safe single-producer single-consumer (SPSC) ring buffer", "lock-free and wait-free"); crossbeam-queue 0.3.14 (`ArrayQueue` bounded MPMC, `SegQueue` unbounded MPMC that allocates segments). |

Not added, on purpose (other skills own them, or no primary source was fetched): allocator internals
and hugepages, SeqLock and Disruptor designs, kernel-bypass networking, the `x86-64-v2`/`v3` CPU levels.

### 8. Errors found in the inputs

- Master guideline, topic 1: "nightly Allocator trait". Out of date: `std::alloc::Allocator` is stable
  since Rust 1.100.0.
- Master guideline, topic 6: `core::hint::likely/unlikely` listed as available. In Rust 1.100 they are
  nightly only; the stable tool is `core::hint::cold_path` (1.95).
- Master guideline, topic 19: `iai-callgrind`. Its successor is `gungraun` (0.20.0); the last
  iai-callgrind release is 0.16.1 (2025-07).
- This kit, round 2: the PGO commands lacked `--target`; the epoll illustration was wrong ("3+
  syscalls per operation").

### 9. "For the maintainer to decide": closed

1. Comment doctrine: decided by the maintainer for the kit's rule; applied (section 4).
2. Cost tables without numbers: decided; sourced figures added, the rest replaced by mechanism and
   measurement (section 3).
3. SPSC queue size: the sound split-handle design is kept, as instructed (section 6).
4. Crate versions: re-checked today (section 2).
5. `rust-idioms/SKILL.md` exists; the link in `SKILL.md` resolves (`bash eng/check-kit.sh` passes).

### `NOTICE.md` (new)

Names the four books consulted for topic checklists (Effective Rust; Programming Rust; Hands-On
Concurrency with Rust; Rust for C++ Developers), what was read of each, and that no text was copied;
lists the sources of the figures.

### Open after round 3

Only what cannot be done without a toolchain or hardware, each stated in the text:

- The loom model was not run under loom.
- The figures in the tables were read from their sources, not measured here; each table names its
  source and gives the measuring method.
- The dhat, mimalloc and core_affinity examples were not compiled with the real crates.

`bash eng/check-kit.sh`: "kit check: 9 rules, 5 hook scripts, 2 skills, 0 agents, 0 commands OK".

## Addendum (2026-11-28), `concurrency-and-memory-model.md`

Two corrections found while writing the `rust-lock-free-concurrency` skill (its log has the sources):

- The `parking_lot::Mutex` row now says that 0.13.0 (2026-10-21) removed automatic eventual fairness;
  fairness comes only from the explicit fair-unlock calls. Source: the parking_lot 0.13.0 changelog.
- `perf lock record/report` was recommended for the wait time on a Rust mutex. perf-lock(1) analyses
  kernel lock types and does not see a user-space mutex; the text now names off-CPU stacks
  (`offcputime`, `perf sched`) and points to `rust-lock-free-concurrency/references/locks.md`. The
  "five causes" list was changed the same way.
