# Code Style and Doctrine

Read this for any answer that produces code. It defines what a delivered snippet
looks like, how diagrams are drawn, which flags are used, and what the tool loop is.

One comment rule covers both the snippets shown to a reader and the code written into
a repository: the rule of `.claude/brainiac/BRAINIAC.md` ("Comments and
documentation"). A comment says why. Code written into a repository also follows that
repository's own rules first; they and the rules in `.claude/rules/` win over this
file where they differ.

## Contents

1. Comment doctrine
2. Snippet completeness contract
3. Cargo profiles and flags
4. Diagram conventions
5. The canonical worked example
6. Tooling workflow
7. Workspace scaffolding

---

## 1. Comment doctrine

A comment states why: the reason, the constraint, the trade-off, the measurement. It
does not restate the code, and a line whose intent is clear from its names gets no
comment. A snippet that explains every line buries the two lines that needed
explaining.

```rust
// Sized for the largest frame the protocol allows, so the read loop never reallocates.
let mut buf: Vec<u8> = Vec::with_capacity(4096);
```

not

```rust
// Create a vector with capacity 4096.
let mut buf: Vec<u8> = Vec::with_capacity(4096);
```

What a comment on a teaching snippet may carry, where it applies:

- **The alternative that lost.** `// Vec<u8>, not [u8; N]: the size is known only at run time, and the one allocation happens at start-up.`
- **The number, with how it was obtained.** `// 9 allocator calls for 1000 pushes without with_capacity, 1 with it (counted with a wrapping GlobalAlloc, Rust 1.100).` A number nobody measured does not go in a comment.
- **The invariant.** `// SAFETY: ptr came from Box::into_raw above and is not aliased; no other handle exists.` Every `unsafe` block has one (foundation 1).
- **The constraint from outside the code.** `// Market-data path: this branch runs once per tick, so it must not allocate.`
- **What the reader cannot see in the source**: a non-obvious algorithm, units and ranges, what the compiler does with the line when that is the point of the snippet (state the compiler version).

A comment goes on its own line above the code it explains, as rustfmt leaves it. A
comment after a closing brace is justified only when the position of the drop is the
point:

```rust
} // The guard drops here, before the write below: no waiter is held up by the I/O.
```

Explanation that is longer than a line or two belongs in the prose around the
snippet, not in it. Doc comments (`///`) go on public items and say what the
signature cannot: `# Errors`, `# Panics`, `# Safety`.

## 2. Snippet completeness contract

A delivered snippet has all six parts:

1. Edition/nightly note at the top of the file as a comment.
2. `Cargo.toml` fragment with pinned versions for every dependency used.
3. Full source: all `use` lines, all items, and `fn main()` or a marked driver.
4. Build command.
5. Run command.
6. `Output` fenced block with the expected stdout.

If the code cannot be run standalone (a Kubernetes controller, an FFI shim needing
a C library), still give the full source and give the command that at least
compiles it (`cargo check`, `cargo build`), plus the minimal environment needed.

## 3. Cargo profiles and flags

```toml
[package]
edition = "2024"                # 2024 edition: stable since 1.85
rust-version = "1.85"           # MSRV: state it, CI enforces it

[profile.release]
opt-level = 3                   # full optimization; use "s"/"z" only when binary size is the constraint
lto = "fat"                     # optimizes across all crates in the graph; "thin" takes much less build time
codegen-units = 1               # one unit per crate: more optimization scope, no parallel codegen, longer builds
panic = "abort"                 # a panic ends the process: no unwinding, no destructors, catch_unwind catches nothing
debug = "line-tables-only"      # file/line info for backtraces and profilers, nothing else (Cargo 1.71+); `debug = 1` is "limited", which is more
overflow-checks = false         # default in release; enable in a "release-checks" profile for soak tests

[profile.bench]
inherits = "release"            # already the default for bench; written out for clarity
debug = true                    # full debug info so profilers attribute samples to source lines
```

These settings trade build time for run time and change behavior (`panic`). In an
existing repo a profile change is its own proposal, with measurements
(`.claude/rules/rust/performance.md`). Cargo reads `[profile]` only from the workspace root
manifest, and ignores `panic` for tests, benchmarks, build scripts and proc macros.

Flag reference:

| Flag | Effect | When |
| --- | --- | --- |
| `-C target-cpu=native` | Enables every instruction-set extension of the build host | Fixed-fleet or self-hosted; never for portable artifacts |
| `-C target-feature=+avx2` | Enables a named feature only | Portable binary with a known floor |
| `-C force-frame-pointers=yes` | Keeps the frame-pointer chain | Needed for `perf record --call-graph fp` to walk the stack |
| `-Z build-std=core,alloc` (Cargo flag) | Builds the standard library crates from source | `no_std`, custom targets; nightly only |
| `-C profile-generate=/tmp/pgo` | Emits PGO instrumentation | PGO step 1 |
| `-C profile-use=/tmp/pgo/merged.profdata` | Consumes the profile | PGO step 2; measure the result |

Lint gate that belongs in every workspace root:

```toml
[workspace.lints.rust]
unsafe_op_in_unsafe_fn = "deny"   # an unsafe operation in an unsafe fn needs its own unsafe block (warn by default in edition 2024)
missing_docs = "warn"

[workspace.lints.clippy]
undocumented_unsafe_blocks = "deny"  # a restriction lint: every unsafe block needs a // SAFETY: comment
```

Each member crate opts in with `[lints] workspace = true`. A crate with no unsafe
code states it with `unsafe_code = "forbid"` (`.claude/brainiac/rust.md`,
foundation 1).

## 4. Diagram conventions

Any spatial or temporal structure gets an ASCII diagram. Text inside boxes reads as
short prose, not bullet fragments or raw numeric dumps.

Memory layout: show byte offsets on the left, alignment boundaries as `|`, padding
as `····`.

```
struct Order { id: u64, px: f64, qty: u32, side: u8 }   // repr(Rust) may reorder

offset  0        8        16       20   21        24
        +--------+--------+--------+----+---------+
        |  id    |  px    |  qty   |side| ····    |   tail padding to align_of = 8
        +--------+--------+--------+----+---------+
        |<------------ 24 bytes ----------------->|
        two orders share one 64-byte line, the third straddles
```

Borrow regions: show the region as a vertical extent next to the source lines.

```
let mut v = vec![1, 2, 3];
let first = &v[0];        ┐  shared borrow region of v begins here
println!("{first}");      ┘  last use ends the region (NLL), so the next line is legal
v.push(4);                   exclusive borrow now allowed
```

Executor/queue topology: name the queue, the owner, and the steal direction.

```
   worker 0                worker 1
 +-----------+           +-----------+
 | LIFO slot |           | LIFO slot |   most recently woken task, cache-warm
 +-----------+           +-----------+
 | local run |<--steal---| local run |   stealing takes half the victim's queue
 |  queue    |           |  queue    |
 +-----------+           +-----------+
        \                     /
         \                   /
          +---------------- global injection queue: tasks spawned from outside
```

## 5. The canonical worked example

This is the shape every code answer takes. Question: "make this hot loop
allocation-free."

**Naive.** One `String` allocation per element, because `format!` returns a new
`String` each time, plus one allocation for the `Vec`.

```rust
// edition 2024, stable
pub fn render(ticks: &[u64]) -> Vec<String> {
    ticks.iter().map(|t| format!("tick={t}")).collect()
}
```

**Optimized.** One buffer, reused; the caller owns it; zero allocations in steady
state.

```rust
// edition 2024, stable
use std::fmt::{self, Write};

/// Writes one line per tick into `out`, replacing what it held.
fn render_into(ticks: &[u64], out: &mut String) -> fmt::Result {
    // `clear` keeps the capacity: a buffer that was large enough for the last call is
    // not reallocated by this one.
    out.clear();
    for t in ticks {
        writeln!(out, "tick={t}")?;
    }
    Ok(())
}

fn main() -> fmt::Result {
    let ticks = [1_u64, 2, 3];
    // Sized once for the largest output expected, so the calls below never allocate.
    let mut buf = String::with_capacity(64);
    render_into(&ticks, &mut buf)?;
    print!("{buf}");
    Ok(())
}
```

Build and run:

```bash
cargo run --release
```

Output:

```
tick=1
tick=2
tick=3
```

Cost note: naive makes `n + 1` allocations per call (counted on Rust 1.100 with a
wrapping `GlobalAlloc`: 4 for these three ticks, one per `String` and one for the
`Vec`) and frees them all when the result is dropped; optimized makes none once the
buffer's capacity covers the output (counted: 0 for the `render_into` call above). That removes the allocator,
fast path and slow path, from the loop. How much time it saves depends on the
allocator and the load: measure it. Verify the counts with
`cargo build --release && valgrind --tool=dhat ./target/release/app` and compare the
`Total: ... blocks` line (Valgrind is the user's to install and run), or with the
`dhat` crate (Domain 3).

## 6. Tooling workflow

Run in this order; each stage catches a class the next cannot.

```bash
cargo fmt --all                                  # normalize before review; no style debates in diffs
cargo clippy --workspace --all-targets --all-features -- -D warnings   # lint: correctness, perf, idiom
cargo test --workspace --all-features            # unit + integration + doctests (`--all` is a deprecated alias of `--workspace`)
cargo +nightly miri test                         # nightly: UB in unsafe: aliasing, provenance, alignment, uninit
RUSTFLAGS="-Zsanitizer=thread" cargo +nightly test -Zbuild-std --target x86_64-unknown-linux-gnu   # nightly: data races in FFI-heavy or raw-thread code
cargo bench                                      # criterion/divan, after correctness
```

The first three are the kit's gates; `.claude/brainiac/rust.md` ("Commands") has
the exact forms, including `CARGO_BUILD_WARNINGS=deny` for newer Cargo, and a repo's
own commands win over both lists. The nightly commands need the user's agreement
(foundation 5).

Notes that matter: Miri cannot call most foreign functions or platform APIs, so it
covers pure-Rust unsafe only, and only on the paths the tests execute.
ThreadSanitizer complements it for the FFI half; it needs the standard library
rebuilt with the sanitizer (`-Zbuild-std`), because uninstrumented code produces
false reports. `loom` covers the atomics half by permuting the possible interleavings
of a small model — it is not a sanitizer and needs the code written against `loom`'s
types (`concurrency-and-memory-model.md` shows the arrangement).

## 7. Workspace scaffolding

```
service/
├── Cargo.toml              # [workspace] members, shared [workspace.dependencies], lints
├── crates/
│   ├── domain/             # pure types and rules; no I/O, no tokio, no serde derive if avoidable
│   ├── ports/              # traits describing what the domain needs from the world
│   ├── adapters-grpc/      # tonic server implementing ports; owns proto codegen
│   ├── adapters-store/     # database/storage implementation of ports
│   └── runtime/            # binary: wires adapters, owns tokio, config, tracing, shutdown
├── benches/                # a member crate of its own: criterion benchmarks against domain and hot paths
└── fuzz/                   # cargo-fuzz targets for parsers and decoders (its own crate)
```

The rule that makes this pay: dependencies point inward. `domain` depends on
nothing; `adapters-*` depend on `ports` and `domain`; `runtime` depends on all of
them and is the only crate that knows the runtime exists. This is what makes the hot
path testable without a network and swappable without touching business logic.
