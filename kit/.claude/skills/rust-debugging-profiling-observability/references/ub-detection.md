# Finding undefined behaviour: Miri, sanitizers, cargo-careful, Valgrind

Safe Rust rules out most memory errors; `unsafe` code, FFI and the code generated for it do
not. This file covers the tools that turn undefined behaviour into a report: what each one
checks, how to run it, where it stops, and how to fit it into CI. Hot-path code is where
`unsafe` concentrates (`get_unchecked`, SIMD, hand-written queues, allocators), so it is where
these tools earn their cost.

Checked on 2026-11-30 against the Miri README (master), the Unstable Book page "sanitizer"
(beta channel, the nightly documentation for `-Zsanitizer`), the cargo-careful README
(0.4.10), the Valgrind 3.28.0 manuals (core, Memcheck, Helgrind, Cachegrind), and
doc.rust-lang.org. The two Rust programs were run on the Rust Playground: natively with
stable 1.100.0 and under Miri on the Playground's nightly with its default settings (Miri
there takes no flags). **The cargo, sanitizer and Valgrind command lines were checked
against their documentation and were not executed**; installing nightly, Miri or `rust-src`
is the user's step.

## 1. Which tool answers which question

| Tool | Runs | Catches | Misses | Toolchain |
|---|---|---|---|---|
| Miri | Tests and binaries, interpreted | Out-of-bounds and use-after-free, uninitialised data, misalignment, invalid values (`bool` 2, bad enum tag), aliasing violations (Stacked or Tree Borrows), data races, some weak-memory effects, leaks, broken intrinsic preconditions | Other executions than the one run; most FFI and system calls; anything its model approximates | Nightly |
| AddressSanitizer (`address`) | The compiled program, instrumented | Heap, stack and global out-of-bounds, use-after-free, leaks (on Linux, through LeakSanitizer) | Aliasing rules, uninitialised reads, races | Nightly, `-Zsanitizer` |
| ThreadSanitizer (`thread`) | The compiled program | Data races on non-atomic memory, in Rust and in instrumented C or C++ | Wrong atomic orderings; `std::sync::atomic::fence`; races that did not happen in the run | Nightly |
| MemorySanitizer (`memory`) | The compiled program | Reads of uninitialised memory | Everything else; needs every line of code instrumented | Nightly |
| RealtimeSanitizer (`realtime`) | The compiled program | Calls with non-deterministic execution time (`malloc`, `free` and the other functions it intercepts) made inside a function marked non-blocking | Calls it does not intercept | Nightly, experimental |
| cargo-careful | The compiled program with a checked standard library | Precondition violations that std's debug assertions check: null or misaligned `ptr::read`/`write`, invalid `mem::zeroed`, collection invariants | Most aliasing and lifetime UB | Nightly |
| Valgrind Memcheck | The unmodified binary on a synthetic CPU | Invalid reads and writes, use of uninitialised values, leaks, through `malloc` interception | Stack and global overflows; allocations that bypass `malloc` | Any |
| loom, shuttle | Small concurrent models | Orderings and interleavings | Code outside the model | Stable |

They are layers. Miri for the `unsafe` code your tests reach; ASan and TSan for the whole
program, FFI included; loom for each lock-free protocol
(`.claude/skills/rust-lock-free-concurrency/references/verification.md`); a fuzzer to reach
inputs nobody wrote down (`.claude/skills/advanced-rust-engineering/references/testing-and-verification.md`).

## 2. Miri

Miri interprets the program's MIR, so it sees every memory access with its provenance and the
rules of the abstract machine, not only what the hardware happened to do. It needs nightly:
the user installs it with `rustup +nightly component add miri`, and runs it with
`cargo +nightly miri test` (or `miri run`, or `miri nextest run`). Check `rustup toolchain list`
before any `cargo +nightly` command here (Miri and the sanitizers alike) and run it with
`RUSTUP_AUTO_INSTALL=0`: since rustup 1.28.1 such a command otherwise installs a missing
toolchain by itself, and installing toolchains is the user's decision
(`.claude/brainiac/BRAINIAC.md`).

### Undefined behaviour that runs fine

```rust
//! Runs and prints the expected numbers natively; Miri reports undefined behaviour.

/// Two mutable elements of one slice.
/// BUG: nothing stops `i == j`, and two live `&mut` to one element are undefined behaviour.
fn pair_mut(values: &mut [u32], i: usize, j: usize) -> (&mut u32, &mut u32) {
    assert!(i < values.len() && j < values.len(), "index out of range");
    let base = values.as_mut_ptr();
    // SAFETY (claimed, incomplete): both indices are in bounds. In bounds is not enough.
    unsafe { (&mut *base.add(i), &mut *base.add(j)) }
}

fn main() {
    let mut values = [10_u32, 20, 30];
    let (a, b) = pair_mut(&mut values, 1, 1);
    *a += 1;
    *b += 1;
    println!("{values:?}");
}
```

Natively, debug and release, it prints `[10, 22, 30]`: a test asserting that result passes.
Under Miri (Stacked Borrows, the default) the run stops at the second reference:

```text
error: Undefined Behavior: trying to retag from <622> for Unique permission at alloc271[0x4], but that tag does not exist in the borrow stack for this location
 --> src/main.rs:9:14
  |
9 |     unsafe { (&mut *base.add(i), &mut *base.add(j)) }
  |              ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  ...
help: <622> was created by a Unique retag at offsets [0x4..0x8]
help: <622> was later invalidated at offsets [0x4..0x8] by a Unique retag
```

The compiler may assume that two `&mut` never overlap and reorder or merge the writes
accordingly; that the program printed the expected result once proves nothing. The fix needs
no `unsafe` at all since Rust 1.86:

```rust
//! The same operation without `unsafe`: the standard library checks that the indices differ.
#![forbid(unsafe_code)]

fn bump_pair(
    values: &mut [u32],
    i: usize,
    j: usize,
) -> Result<(), std::slice::GetDisjointMutError> {
    let [a, b] = values.get_disjoint_mut([i, j])?;
    *a += 1;
    *b += 1;
    Ok(())
}

fn main() {
    let mut values = [10_u32, 20, 30];
    assert!(bump_pair(&mut values, 0, 2).is_ok());
    assert!(bump_pair(&mut values, 1, 1).is_err()); // overlapping indices are an error, not UB
    assert_eq!(values, [11, 20, 31]);
    println!("{values:?}");
}
```

(Clean natively, under Clippy and under Miri.)

### What Miri cannot tell you

From its README:

- **It is not a soundness proof.** It checks the executions it runs. A function that is
  unsound for some input is reported only if a test passes that input.
- **It does not catch every violation** of Rust's rules: its model approximates them.
- **One execution per seed.** Scheduling, address choice and weak-memory behaviour come from
  a seeded random generator (seed 0 by default, preemption probability 0.01 at the end of a
  basic block, one virtual CPU reported to the program). `-Zmiri-many-seeds` runs several.
- **Platform APIs and FFI** are mostly unavailable: only some system calls are shimmed and
  networking is not supported. Code that calls C or does I/O needs a `#[cfg(miri)]` stand-in
  or `#[cfg_attr(miri, ignore)]` on its test.
- **Weak memory** emulation is incomplete: there are legal behaviours Miri never produces.
- **Speed**: it is an interpreter. Run small inputs under it (`if cfg!(miri) { 100 } else
  { 100_000 }`) and scope the CI job to the crates that contain `unsafe`.

### Flags worth knowing (set through `MIRIFLAGS`)

| Flag | Effect |
|---|---|
| `-Zmiri-tree-borrows` | Tree Borrows instead of Stacked Borrows. Both are experimental models, not the language definition; running both separates a real bug from a model-specific report |
| `-Zmiri-strict-provenance` | Integer-to-pointer casts stop execution: for code meant to follow the strict provenance APIs |
| `-Zmiri-symbolic-alignment-check` | Alignment judged from the allocation's requested alignment, not from the address the allocator happened to return |
| `-Zmiri-many-seeds=0..64` | Runs the program with each seed in the range (the default range is `0..64`); `-Zmiri-many-seeds-keep-going` continues after a failure |
| `-Zmiri-seed=<n>` | Reproduces one failing seed |
| `-Zmiri-preemption-rate=<p>`, `-Zmiri-num-cpus=<n>` | More thread switches; a CPU count for code that sizes pools from it |
| `-Zmiri-compare-exchange-weak-failure-rate=<p>` | How often `compare_exchange_weak` fails spuriously (default 0.8): a retry loop that only works on strong failure shows up |
| `-Zmiri-disable-isolation` | Lets the program read the host's environment, files, clock and randomness |
| `-Zmiri-ignore-leaks` | No leak check; lets threads outlive `main` |
| `-Zmiri-backtrace=full` | Unpruned backtraces in reports |

Flags the README marks as unsound, because they make Miri miss UB:
`-Zmiri-disable-alignment-check`, `-Zmiri-disable-data-race-detector`,
`-Zmiri-disable-stacked-borrows` (it turns off Tree Borrows as well), `-Zmiri-disable-validation`,
`-Zmiri-native-lib`. Older material also names
`-Zmiri-check-number-validity` and `-Zmiri-tag-raw-pointers`; neither is in the current
README, so remove them from scripts.

### Running it well

- `cargo miri nextest run` runs each test in its own process, so every failing test is
  reported instead of only the first; doctests are not supported there.
- `cargo miri test --target s390x-unknown-linux-gnu` interprets the code as a big-endian
  target on any host: the cheapest test of byte-order assumptions in a wire decoder.
- Every hot-path `unsafe` block (an unchecked index, a raw-pointer ring buffer, a transmute
  of a received frame) has a test that reaches it with small inputs and runs under Miri. When
  an intrinsic or system call is unsupported, test the scalar fallback under Miri and the
  intrinsic path natively under the sanitizers.

## 3. Sanitizers

All of them are unstable in 1.100: `-Zsanitizer=<name>` on a nightly compiler. From the
Unstable Book:

| Sanitizer | Value | Linux targets listed |
|---|---|---|
| AddressSanitizer | `address` | `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu` (also Apple, FreeBSD, Fuchsia targets) |
| HWAddressSanitizer | `hwaddress` | `aarch64-unknown-linux-gnu`, `aarch64-linux-android` |
| LeakSanitizer | `leak` | `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`; also part of ASan on Linux |
| MemorySanitizer | `memory` | `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu` |
| ThreadSanitizer | `thread` | `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu` |
| RealtimeSanitizer | `realtime` | none listed on the page |

There is no `undefined` value: Rust has no UndefinedBehaviorSanitizer option. The page also
lists sanitizers meant for production hardening (`cfi`, `kcfi`, `safestack`,
`shadow-call-stack`, `memtag`, `dataflow`); those belong to security hardening.

```bash
# not executed here; from the Unstable Book. The user installs nightly and rust-src.
export RUSTFLAGS=-Zsanitizer=address RUSTDOCFLAGS=-Zsanitizer=address
cargo +nightly test -Zbuild-std --target x86_64-unknown-linux-gnu

export RUSTFLAGS=-Zsanitizer=thread RUSTDOCFLAGS=-Zsanitizer=thread
cargo +nightly test -Zbuild-std --target x86_64-unknown-linux-gnu

export RUSTFLAGS='-Zsanitizer=memory -Zsanitizer-memory-track-origins' \
       RUSTDOCFLAGS='-Zsanitizer=memory -Zsanitizer-memory-track-origins'
cargo clean
cargo +nightly test -Zbuild-std --target x86_64-unknown-linux-gnu
```

Why each part is there:

- **`--target`**, even for the host: without it `RUSTFLAGS` also reaches build scripts and
  procedural macros, which then run instrumented.
- **`-Zbuild-std`** rebuilds the standard library with the same instrumentation. The book
  recommends it for all sanitizers, says it is strictly necessary for MemorySanitizer, and
  warns that ThreadSanitizer gives false reports unless all code, including every
  synchronisation operation, is instrumented. C and C++ dependencies need the matching Clang
  `-fsanitize` option for the same reason.
- **ThreadSanitizer does not support `std::sync::atomic::fence`** or synchronisation done in
  inline assembly: code that relies on fences (a seqlock, some queues) gets false reports.
  Verify those protocols with loom and Miri instead.
- **`RUSTDOCFLAGS`** so that doctests are instrumented too.

**RealtimeSanitizer for hot paths.** Between entering and leaving a function marked
`#[sanitize(realtime = "nonblocking")]`, it reports every call with a non-deterministic
execution time that it intercepts, `malloc` and `free` among them: the rule a hot path
follows. Your own slow functions can be marked `"blocking"` (the book's example is a
user-space spinlock) so that calling them from a real-time context is reported too; the
default for unmarked functions is `"caller"`. Nightly only, behind the `sanitize` feature:

```rust
// not compiled here: needs nightly and `-Zsanitizer=realtime`; syntax from the Unstable Book
#![feature(sanitize)]

#[sanitize(realtime = "nonblocking")]
fn on_market_data(book: &mut Book, update: &Update) {
    book.apply(update); // a heap allocation anywhere below this call is reported
}
```

Run the hot-path tests under it in a nightly CI job; the production build is unaffected.
The page lists no targets for it and refers to Clang's RealtimeSanitizer documentation for
the list of intercepted functions, so check both before relying on it. A counting global
allocator gives the allocation half of the same check on stable
(`.claude/skills/rust-memory-allocators/references/hidden-allocations.md`).

## 4. cargo-careful

`cargo-careful` (0.4.10, nightly from the last three months) builds the standard library
with its debug assertions and adds run-time checks, then runs the tests or the program:

```bash
# not executed here; the user installs it with `cargo install cargo-careful`
cargo +nightly careful test
cargo +nightly careful run -- <args>
```

- Checks added, per its README: alignment and non-null for `ptr::read` and `ptr::write`,
  internal consistency of collections, `mem::zeroed` and the deprecated `mem::uninitialized`
  panic for types that do not allow it (`-Zstrict-init-checks`), extra checks in constant
  evaluation (`-Zextra-const-ub-checks`). It sets `cfg(careful)`.
- Against Miri: it runs real system calls and FFI at close to native speed, and catches far
  less. Use it for the tests Miri cannot run.
- `-Zcareful-sanitizer` adds AddressSanitizer (experimental; leak detection off unless
  `ASAN_OPTIONS` says otherwise).

## 5. Valgrind with Rust

Valgrind 3.28.0 (2026-10-23) runs the unmodified binary on a synthetic CPU. Memcheck works on
Rust programs; use it where Miri cannot go (FFI, system calls) and nightly sanitizers are not
an option.

- **It sees only allocations it can intercept.** Memcheck, Massif and DHAT replace `malloc`,
  `free` and their relatives in any shared library and in the executable when they are
  exported as global symbols (manual, `--soname-synonyms`). Rust's default global allocator
  calls the C library's `malloc`, so it is seen. A global allocator with its own symbol
  names is not: `tikv-jemallocator` builds jemalloc with the `_rjem_` prefix unless the
  `unprefixed_malloc_on_supported_platforms` feature is on, and then Valgrind sees jemalloc's
  large mappings, not your allocations. Keep a Cargo feature that switches back to the system
  allocator for Valgrind and heaptrack runs.
- **Helgrind and DRD** understand POSIX pthreads; the Helgrind manual says it works best when
  a program uses only that API and that custom primitives must be described with its
  `ANNOTATE_*` macros. std's `Mutex`, `RwLock` and `Condvar` on Linux are built on futexes,
  not on pthread mutexes, so these tools do not see them as locks. Use ThreadSanitizer and
  Miri for Rust.
- **Cachegrind and Callgrind** count instructions exactly. In the current manual Cachegrind's
  cache and branch simulation are off by default (`--cache-sim=no`, `--branch-sim=no`);
  older books show cache statistics as the default output. The instruction counts are what
  `gungraun` builds on (`benchmarking.md`).

## 6. In CI

A layout that matches cost to value, on top of the ordinary test job:

| Job | Command (the user's CI runs it) | Scope |
|---|---|---|
| Miri | `cargo +nightly miri nextest run -p <crates with unsafe>` | Every change to those crates |
| Miri, schedules | `MIRIFLAGS="-Zmiri-many-seeds=0..32" cargo +nightly miri test -p <concurrent crate>` | Nightly schedule |
| ASan | as in section 3, `--target x86_64-unknown-linux-gnu` | Every change, or nightly if slow |
| TSan | as in section 3 | Crates with threads, nightly schedule |
| loom | `RUSTFLAGS="--cfg loom" cargo test --release -p <crate> --lib` | Lock-free crates |
| Fuzz | `cargo +nightly fuzz run <target> -- -max_total_time=600` | Parsers at trust boundaries |

Pin the nightly date in the CI configuration, so that a Miri or sanitizer report does not
appear and disappear with the toolchain.

## Sources

- Miri README, master branch (github.com/rust-lang/miri), read 2026-11-30.
- The Unstable Book, "sanitizer" (doc.rust-lang.org/beta/unstable-book/compiler-flags/sanitizer.html).
- cargo-careful README (github.com/RalfJung/cargo-careful); crates.io for 0.4.10.
- Valgrind 3.28.0 manuals: core (`--soname-synonyms`), Helgrind, Cachegrind
  (valgrind.org/docs/manual/).
- tikv-jemallocator `jemalloc-sys` README (features and symbol prefix).
- doc.rust-lang.org: `slice::get_disjoint_mut` (stable since 1.86.0).
