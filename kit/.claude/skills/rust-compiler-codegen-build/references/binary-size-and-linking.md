# Binary size, layout and linking

What is in a Rust binary and why, the tools that attribute its size, how to read an
executable from Rust code, which linker runs, and what static linking with musl changes.

Checked on 2026-11-27 against each tool's README or docs.rs page, the rustc book, the
Reference ("Linkage"), the Rust release notes and the platform-support page, for Rust
1.100.0. The Rust example was built and run on the Rust Playground. Shell commands were
checked against the manuals and **not executed here**. Facts about GNU binutils, lld, mold
and ELF that are not specific to Rust were cross-checked against this kit's C++ edition,
whose text was verified against those tools' manuals.

## 1. Why size matters on a hot path, and when it does not

File size is rarely the problem. What matters is how much **hot** code there is and how it
is spread:

- Instructions are fetched through the instruction cache and translated through the iTLB.
  Hot code that is spread over many pages, with cold code in between, misses both more
  often.
- Monomorphisation multiplies code: the same generic function compiled for twenty types is
  twenty bodies. If several are hot, they compete for the same cache.
- Aggressive inlining copies a body into every caller.

So the question is not "how big is the file" but "is the front end a bottleneck", which
`perf stat` answers (`measuring-and-review.md`): instruction-cache and iTLB misses, and the
front-end-bound share of the top-down breakdown. If it is not, shrinking the binary changes
deployment size and nothing else. The tools that change layout from a profile are PGO and
BOLT (`lto-pgo-bolt.md`).

## 2. Attributing size

| Question | Tool | Notes |
|---|---|---|
| How big are the sections? | `cargo size --release -- -A` (cargo-binutils 0.4.0), or `size`, `readelf -SW` | `.text` is code, `.rodata` constants and strings, `.eh_frame` unwind tables, `.data`/`.bss` writable data |
| Which functions and crates fill `.text`? | `cargo bloat --release -n 30`, `cargo bloat --release --crates` (cargo-bloat 0.12.1) | ELF, Mach-O and PE. Its README: per-crate numbers "are a result of guesswork". Needs symbols. Last release May 2024 |
| Which generic functions are instantiated most, and how much IR do they produce? | `cargo llvm-lines --release` (cargo-llvm-lines 0.4.48) | Counts lines of LLVM IR and copies per function, before optimisation: a measure of compile work and potential size |
| Which symbols are largest? | `cargo nm --release -- --print-size --size-sort` | Demangled by cargo-binutils |
| What does a function look like? | `cargo objdump --release -- --disassemble --no-show-raw-insn`, or `cargo asm` | `pipeline-and-reading-output.md` |
| Why is this function in a **WebAssembly** module? | `twiggy` 0.8.0 | Its README: "a code size profiler for Wasm". It is not a tool for ELF binaries |

- **cargo-binutils** wraps the LLVM tools that the rustup component `llvm-tools` installs
  (`rust-<tool>` runs `llvm-<tool>`; its README shows `nm`, `objcopy`, `objdump`, `size` and
  `strip`) and adds `cargo <tool>` subcommands that build first. Its README warns that the tools'
  availability and options are not covered by Rust's stability promise. The component and
  the crate are installed by the user.
- **cargo-llvm-lines and crates.** By default it shows the root crate only, and a generic
  function is counted in the crate that instantiates it. Its README gives the way to see
  everything at once: `CARGO_PROFILE_RELEASE_LTO=fat cargo llvm-lines --release`.
- **What to do with the answer.** A generic function with hundreds of copies and a large
  body: move the body into a non-generic inner function (`codegen-control.md`, section 4).
  A dependency that dominates: check which of its features are on (`build-system.md`).
  Formatting and panic machinery near the top: look at how many distinct panic messages and
  `format!` call sites the hot crate has.
- The same questions about any ELF file, Rust or not, are answered by `readelf`, `nm`,
  `objdump` and `bloaty`; the C++ edition of this kit documents them in detail.

## 3. Reading object files from Rust: `object` and `goblin`

Two maintained libraries parse executables, for tools that check artifacts in a pipeline
(does the release binary contain a given symbol, how large is its text, is a section
present).

- **`object`** (0.41.0, gimli-rs): a unified read interface over ELF, Mach-O, PE/COFF, XCOFF
  and Wasm (`object::File`, with the `Object`, `ObjectSection` and `ObjectSymbol` traits), a
  low-level interface per format, and a writer for relocatable objects.
- **`goblin`** (0.10.7): parsers for ELF, Mach-O, PE and Unix archives that expose the
  format's own structures (`goblin::Object::parse` returns an enum with one variant per
  format). Closer to the file layout; convenient when the tool needs format-specific fields.

```rust
// Cargo.toml: object = "0.41", rustc-demangle = "0.1"
// Prints the size of each section of an executable and its ten largest functions.
use object::{Object, ObjectSection, ObjectSymbol, SymbolKind};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    // The file to inspect: the first argument, or this program itself.
    let path = match std::env::args_os().nth(1) {
        Some(path) => std::path::PathBuf::from(path),
        None => std::env::current_exe()?,
    };
    let bytes = std::fs::read(&path)?;
    let file = object::File::parse(bytes.as_slice())?;
    println!(
        "{}: {:?}, {:?}",
        path.display(),
        file.format(),
        file.architecture()
    );

    for section in file.sections() {
        let name = section.name().unwrap_or("<non-UTF-8 name>");
        if matches!(name, ".text" | ".rodata" | ".data" | ".bss" | ".eh_frame") {
            println!("{name:12} {:>10} bytes", section.size());
        }
    }

    // `symbols()` reads the static symbol table, which `strip = "symbols"` removes.
    let mut functions: Vec<(u64, String)> = file
        .symbols()
        .filter(|symbol| symbol.kind() == SymbolKind::Text && symbol.size() > 0)
        .filter_map(|symbol| {
            let name = symbol.name().ok()?;
            // `{:#}` prints the demangled name without the trailing hash of the legacy scheme.
            Some((
                symbol.size(),
                format!("{:#}", rustc_demangle::demangle(name)),
            ))
        })
        .collect();
    functions.sort_unstable_by(|a, b| b.cmp(a));
    for (size, name) in functions.iter().take(10) {
        println!("{size:>8}  {name}");
    }
    println!("{} functions with a size", functions.len());
    Ok(())
}
```

Built and run on the Rust Playground against the versions it carries (object 0.39.1 at the
first check; on 2026-12-07 it listed 0.39.1 and 0.40.0, and the program ran again;
rustc-demangle 0.1.28); with no argument it inspects itself and printed the ELF section sizes
and the ten largest functions of the test binary. The items used (`File::parse`,
`File::format`, `Object::architecture`, `sections`, `symbols`, `ObjectSection::name` and
`size`, `ObjectSymbol::kind`, `size` and `name`, `SymbolKind::Text`) were checked to have
the same signatures in the 0.41.0 documentation. No `goblin` example was compiled: it is
not on the Playground.

## 4. Making a binary smaller

Profile keys, each documented in the Cargo book (`profiles-and-flags.md`):

```toml
[profile.small]
inherits = "release"
opt-level = "s"        # or "z"; try both, the Cargo book says neither is always smaller
lto = "fat"
codegen-units = 1
panic = "abort"        # behaviour change
strip = "symbols"      # no symbol names: no useful backtraces, no profiling, no BOLT
```

- The standard library arrives precompiled, so the profile does not reach it. Rebuilding it
  with the profile's settings (`-Zbuild-std`) and the options that remove panic messages
  (`-Zlocation-detail`, `panic = "immediate-abort"`) are unstable in 1.100: nightly only.
- `strip = "debuginfo"` keeps function names and removes the rest; it is the setting that
  costs nothing at run time and keeps profilers working.
- Size optimisation and hot-path speed pull in opposite directions (`"z"` turns loop
  vectorisation off). A latency-critical binary uses these settings only for artifacts
  where size is a hard limit.
- The linker already removes unreferenced sections in a Rust build; the rustc option that
  would keep them, `-C link-dead-code`, is off by default.

## 5. Which linker runs

rustc does not link by itself. On Unix-like targets it calls the C compiler driver (`cc`),
which calls the linker (rustc book, `-C linker`).

| Linker | State for Rust on 2026-11-27 |
|---|---|
| lld (`rust-lld`, shipped with rustc) | **The default on `x86_64-unknown-linux-gnu` since Rust 1.90.** rustc passes `-fuse-ld=lld` to the driver together with the path of its own copy, and falls back to the system default if the driver rejects the flag. Some Wasm and AArch64 targets used it before |
| GNU ld (`ld.bfd`) | Whatever the system `cc` uses by default: still what every other Linux target gets unless configured |
| mold 3.0.0 | Opt-in. Fast; its manual says it supports only a limited set of linker-script features |
| wild 0.11.0 | Opt-in. Linux on x86-64, AArch64, RISC-V and others; its README states the goal as speed for iterative development and lists incremental linking as not yet implemented |
| gold | Deprecated by GNU binutils (removed from the default source tarball in 2.44). Do not adopt |

```toml
# .cargo/config.toml

# Back to the system linker on x86-64 Linux (the opt-out the 1.90 announcement gives):
[target.x86_64-unknown-linux-gnu]
rustflags = ["-Clinker-features=-lld"]

# mold, as its README shows it (clang as the driver accepts any -fuse-ld value):
# [target.'cfg(target_os = "linux")']
# linker = "clang"
# rustflags = ["-C", "link-arg=-fuse-ld=mold"]
```

What to know:

- **The linker affects build time first.** The announcement for 1.90 reports for ripgrep a
  link step seven times shorter on an incremental rebuild and 40% less end-to-end time,
  20% for a from-scratch debug build. Those are its figures for that program; the effect
  grows with binary size and debug information.
- **It can affect the binary.** Linkers differ in section order, in what they fold or
  discard, and in the segments they create. lld "is not bug-for-bug compatible with GNU ld"
  (same announcement). A change of linker is a change of artifact: rerun the tests and the
  latency benchmark.
- **Profilers notice.** With lld, the flamegraph README asks for
  `-Clink-arg=-Wl,--no-rosegment` so that `perf` produces accurate stacks
  (`.claude/skills/advanced-rust-engineering/references/performance-tuning.md`).
- Only the `lld` linker feature and the `-linker` self-contained component are stable
  options, and only on `x86_64-unknown-linux-gnu` (rustc book). Everything else goes through
  `-C linker` and `-C link-arg`.
- Remember that `[target.*] rustflags` replaces `[build] rustflags` and that `RUSTFLAGS`
  replaces both (`profiles-and-flags.md`, section 4): a linker setting can vanish that way.
- lld and mold can fold identical functions (`--icf=safe`, passed as
  `-C link-arg=-Wl,--icf=safe`). Monomorphised code has many byte-identical bodies, so this
  is a plausible size reduction; it was not measured here, and folded functions share one
  name in profiles and backtraces.

## 6. Static linking and musl

- **Rust code is linked statically by default**; what remains dynamic is the C runtime and
  any native library. `-C target-feature=+crt-static` asks for a static C runtime,
  `-crt-static` for a dynamic one (Reference, "Static and dynamic C runtimes"). Targets
  that do not support the switch ignore it: inspect the result (`readelf -dW app` lists the
  `NEEDED` libraries of a dynamic executable).
- **`x86_64-unknown-linux-musl` is static by default** (the Reference lists it with the
  ARM and i686 musl targets; `rustc --print cfg --target x86_64-unknown-linux-musl` shows
  `target_feature="crt-static"`). It is a Tier 2 target with host tools; the bundled musl is
  1.2.5 since Rust 1.93. Since Rust 1.90 the Tier 3 musl targets link dynamically by
  default.
- What a fully static binary gives: one file, no dependency on the host's libc version, a
  container image from `scratch`.
- **What it changes for a latency-critical service:**
  - **The allocator is musl's `malloc`.** `std::alloc::System` calls the C library's
    allocator, and that is now a different implementation from glibc's, with different
    behaviour under many threads. Benchmark the allocation-heavy paths on the musl build
    itself, and decide about a `#[global_allocator]` with numbers
    (`.claude/skills/rust-memory-allocators/SKILL.md`).
  - **No interposition.** `LD_PRELOAD` tools (allocator replacement, kernel-bypass socket
    libraries) do nothing to a static executable
    (`.claude/skills/rust-async-io-networking/references/kernel-bypass.md`).
- **glibc builds are dynamic and tied to a minimum glibc version.** The platform-support
  page gives the floor for the Rust standard library itself (glibc 2.17 and kernel 3.2 for
  `x86_64-unknown-linux-gnu`), but a binary built on a newer distribution can require newer
  symbol versions of that machine's glibc. Build on the oldest supported distribution, or
  target a glibc version explicitly (`cross-compilation.md`, cargo-zigbuild).
- Treat "musl or glibc" as a deployment decision with a benchmark attached, like the target
  CPU.

## Sources

- READMEs: `RazrFalcon/cargo-bloat`, `dtolnay/cargo-llvm-lines`,
  `rust-embedded/cargo-binutils`, twiggy, `rui314/mold`, `wild-linker/wild`; docs.rs: object
  0.41.0 (crate page; `read::Object`, `ObjectSection`, `ObjectSymbol`, `File`,
  `SymbolKind`), goblin 0.10.7; crates.io and the GitHub API for versions and dates.
- rustc book: "Codegen options" (`linker`, `linker-features`, `link-self-contained`,
  `link-arg`, `link-dead-code`, `strip`), "Platform support".
- Rust Blog, "Faster linking times with 1.90.0 stable on Linux using the LLD linker"
  (2025-09-01); release notes 1.90 and 1.93.
- Rust Reference, "Linkage" (static and dynamic C runtimes).
- Cargo book: "Profiles"; unstable features (`build-std`, `panic-immediate-abort`); the
  Unstable Book (`location-detail`).
- This kit's C++ edition (`cpp-compilers-codegen`, binaries and linking) for gold, mold's
  linker-script limits and identical-code folding in lld.
- Compiler Explorer, rustc 1.100.0 (`--print cfg --target x86_64-unknown-linux-musl`).
