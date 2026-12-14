# Log: `rust-compiler-codegen-build` skill (new)

Dates: 2026-11-27 (sources fetched, files written, examples compiled) and 2026-11-28 (the
last four compiler checks in the observations table, and a second run of the verification
script over the published blocks, same results). Scope: `kit/.claude/skills/rust-compiler-codegen-build/` (`SKILL.md`,
`NOTICE.md` and nine files under `references/`). The skill is new; nothing was imported. It
serves items 4, 5, 6, 7, 8 and 25 of the maintainer's master guideline, Rust column.

## How the content was verified

- **Toolchain for programs:** the Rust Playground, stable channel, rustc 1.100.0
  (2026-11-09), edition 2024, debug mode; rustfmt 1.11.0; Clippy 0.1.100 with default lints;
  Miri and the one nightly example on the Playground's nightly (rustc 1.102.0-nightly,
  2026-11-25). Rust 1.100.1 was released on the day of the check (a library inference fix,
  per the release notes); the Playground still served 1.100.0.
- **Published text is what was compiled.** After the files were written, a script extracted
  every `rust` block from the published files and sent each to `/format` (must come back
  unchanged), `/clippy`, `/execute` and, when the block contains `unsafe`, `/miri`.
- **Compiler output:** Compiler Explorer, compiler `r11000` (rustc 1.100.0, LLVM 23.1.5 per
  `-vV`), options `-C opt-level=3 --edition=2024` plus what each statement names; targets
  x86-64 (default) and `--target aarch64-unknown-linux-gnu`. Compiler Explorer builds an
  `rlib` and defaults to edition 2015: both facts are in the skill because both caused a
  wrong first reading here.
- **Facts** come from pages fetched on the day. Stabilisation versions are from the release
  notes (`doc.rust-lang.org/stable/releases.html`). Crate versions, dates and minimum Rust
  versions are from the crates.io API; repository state from the GitHub API.
- **Not executed:** every shell command, every Cargo configuration, and the PGO, BOLT,
  cross-language LTO, cross-compilation and reproducibility pipelines. No toolchain is
  installed on this machine. Each file says so at its top.

## Results: 14 Rust blocks

| Block | Format | Clippy | Run | Miri |
|---|---|---|---|---|
| `pipeline-and-reading-output.md` 1 (`checked_get`) | unchanged | clean | exit 0 | not needed |
| `codegen-control.md` 1 (hints) | unchanged | clean | exit 0 | not needed |
| `codegen-control.md` 2 (bounds checks) | unchanged | clean | exit 0 | not needed |
| `codegen-control.md` 3 (`get_unchecked` behind a validating type) | unchanged | clean | exit 0 | clean |
| `codegen-control.md` 4 (generic, `dyn`, enum) | unchanged | clean | exit 0 | not needed |
| `codegen-control.md` 5 (`multiversion`) | unchanged | clean | exit 0, against multiversion 0.8.1 (the Playground's version; current is 0.9.2, same attribute syntax per docs.rs) | not needed |
| `simd-and-asm.md` 1 (auto-vectorisation) | unchanged | clean | exit 0 | not needed |
| `simd-and-asm.md` 2 (`std::arch` with dispatch) | unchanged | clean | exit 0; the Playground CPU reports AVX2, so the AVX2 path ran | clean, **SSE2 path only**: under Miri `is_x86_feature_detected!("avx2")` is false and the Playground accepts no Miri flags |
| `simd-and-asm.md` 3 (`wide` 1.7.1) | unchanged | clean | exit 0 | not needed |
| `simd-and-asm.md` 4 (`std::simd`) | unchanged (nightly rustfmt) | clean (nightly) | exit 0 on nightly | clean (run although it has no `unsafe`) |
| `simd-and-asm.md` 5 (`asm!`) | unchanged | clean | exit 0 | **cannot run**: "unsupported operation: inline assembly is not supported" |
| `binary-size-and-linking.md` 1 (`object`) | unchanged | clean | exit 0, against object 0.39.1 (the Playground's version; current is 0.41.0, signatures of the items used checked on docs.rs) | not needed |
| `build-system.md` 1 (`build.rs` with `cc`) | unchanged | clean (cc 1.11.1) | **not run**: needs Cargo's build-script environment, a C compiler and two C files | not needed |
| `build-system.md` 2 (`xtask`) | unchanged | clean | exits with status 2 and the usage line, as written, when given no argument; its `cargo` invocations were not executed | not needed |

AArch64: the `std::arch` program (NEON module) and the `asm!` program (`mrs`) compile for
`aarch64-unknown-linux-gnu` on Compiler Explorer. Neither was executed on AArch64.

Not compiled at all, and no code given: `pulp`, `macerator`, `goblin`, `bindgen`, `cxx`
(none is on the Playground). Their entry points are named from docs.rs or their guides.

## Assembly and compiler observations (all rustc 1.100.0, Compiler Explorer)

| Statement in the skill | Evidence |
|---|---|
| A small public non-generic function has no code in its `rlib` | A nine-line `pub fn` summing loop produced `asmSize` 160 and no instructions; with `#[inline(never)]` it appeared |
| Edition default 2015 on Compiler Explorer | `u32::try_from` failed with E0599 until `--edition=2024` was added |
| MIR, LLVM IR and assembly of `checked_get` | `--emit=mir=-`, `--emit=llvm-ir=- -C debuginfo=0`, default asm output |
| v0 mangling by default | Symbol `_RNvCsaSDbxP0OLGG_7example11checked_get` in the IR |
| Bounds-check table (9 functions) | Per-function count of calls to `panic_bounds_check` and `slice_index_fail`, and a reading of the loops of `scale_to`, `scale_resliced`, `gather`, `gather_bytes`, `parse_header` |
| `for i in 0..v.len()` has no check; `assert!` before the loop works like reslicing | Two extra functions compiled for this purpose: 0 and 1 panic call sites, both vectorised |
| `select_unpredictable` gives `cmovb` on x86-64 and a branch on AArch64 | Listings of `lower_bound` and `lower_bound_branchy` for both targets |
| Dispatch table (6 functions) | Listings: `total_generic::<Flat>` 3 instructions; `total_dyn` `call r13` in the loop; `known_target` 4 instructions |
| `get_unchecked` example: one compare on entry, none in the loop | Listing |
| `sum_f32` scalar, lanes and `algebraic_add` vectorised | `addss` chain against `addps`; `-C remark=loop-vectorize -C debuginfo=1` output quoted |
| AVX2 without POPCNT compiles `count_ones` in software | Listing of `count_avx2` with `enable = "avx2"` (15 instructions) and with `"avx2,popcnt"` (`popcnt`) |
| An assertion with `is_x86_feature_detected!` in the entry function costs a cache load and bit tests per call | Listing of that variant |
| `asm!` multiply and plain `u128` multiply compile to the same `mul` | Unfiltered listing (the default filter hides the `#APP` block) |
| `-C overflow-checks=on` prevents vectorisation of a `+=` sum | `paddd` against `add` and `jb` per element |
| `panic=unwind` against `abort` | 87 against 77 instructions for one function; `_Unwind_Resume` present or absent |
| `-C panic=immediate-abort` is nightly-only | rustc 1.100.0: "requires `-Zunstable-options` and a nightly compiler" |
| x86-64 level table; AArch64 and musl defaults | `--print cfg -C target-cpu=x86-64[-v2|-v3|-v4]`, `--print cfg --target ...`, `--print target-cpus` |
| A safe call of an SSE2 intrinsic from a plain function is rejected | E0133 with the note quoted in `codegen-control.md` (first draft of the SIMD example) |
| A missing profile file is a hard error | `-Cprofile-use=/nonexistent/merged.profdata`: "error: file ... passed to `-C profile-use` does not exist"; the same wording for `-C profile-sample-use` |
| PGO instrumentation counters are plain increments | `-Cprofile-generate=...`: `inc qword ptr [rip + .L__profc_example::checked_get]`, no `lock` prefix. The skill labels the lost-count consequence as an inference |
| `-Zdebuginfo-for-profiling` is not available on stable | "error: the option `Z` is only accepted on the nightly compiler" |
| Compiler Explorer offers MIR and LLVM IR views for rustc 1.100.0 | Its API (`/api/compilers/rust?fields=...`): `supportsRustMirView` and `supportsIrView` true, `supportsOptOutput` false |

## Sources fetched, per file

- **`pipeline-and-reading-output.md`**: rustc book (command-line arguments, codegen options,
  symbol mangling, v0 format); rustc dev guide (overview, HIR, THIR, MIR, MIR optimisations,
  monomorphisation, codegen, debugging); release notes; READMEs of rustc_codegen_cranelift,
  rustc_codegen_gcc, mrustc, cargo-show-asm, cargo-expand (and its `src/main.rs`, for
  `RUSTC_BOOTSTRAP`); rustup components history page; Compiler Explorer compiler list.
- **`profiles-and-flags.md`**: Cargo book (profiles, configuration, build cache, unstable
  features); rustc book (codegen options); release notes.
- **`lto-pgo-bolt.md`**: rustc book (PGO, linker-plugin LTO, codegen options); cargo-pgo
  README and `src/bolt/*.rs`; LLVM `bolt/README.md`; rustup book (components); Rust
  Performance Book (build configuration).
- **`codegen-control.md`**: Reference (code generation attributes); std documentation
  (`hint` module and five functions, `likely` on nightly, slice, `is_x86_feature_detected`);
  Rust Performance Book (inlining, bounds checks); docs.rs multiversion 0.9.2 and 0.8.1.
- **`simd-and-asm.md`**: std documentation (`arch`, `f32`, nightly `simd`); Reference
  (inline assembly); Miri README; docs.rs wide, safe_arch, pulp, macerator; portable-simd
  README.
- **`binary-size-and-linking.md`**: READMEs of cargo-bloat, cargo-llvm-lines,
  cargo-binutils, twiggy, mold, wild; docs.rs object 0.41.0 (five pages) and goblin; Rust
  Blog (lld on 1.90); Reference (linkage); rustc book (platform support); Unstable Book.
- **`build-system.md`**: Cargo book (workspaces, features, resolver, specifying
  dependencies, build scripts and examples, environment variables, timings, build cache,
  lints, FAQ, `cargo build`, `cargo tree`, `cargo vendor`); rustc book (remap source paths);
  docs.rs cc 1.12.0 and cargo-hakari; bindgen User Guide; cxx.rs; READMEs of cargo-xtask,
  sccache (and `docs/Rust.md`), cargo-udeps, cargo-machete; nexte.st (four pages); rustup
  book (overrides).
- **`cross-compilation.md`**: rustc book (platform support, tier policy); rustup book
  (cross-compilation); READMEs of cross, cargo-zigbuild, dinghy; Zig download index; QEMU
  user-mode documentation; Miri README.
- **`measuring-and-review.md`**: `perf-stat(1)`, `perf-annotate(1)`, `perf-list(1)`.

## The guideline's names, each checked

| Name | Result |
|---|---|
| `goblin` 0.10.7, `object` 0.41.0 | Maintained; documented in `binary-size-and-linking.md` |
| `cargo-binutils` 0.4.0 | Maintained (Embedded WG); proxies the `llvm-tools` component |
| `cargo-bloat` 0.12.1 | Works on ELF, Mach-O, PE; **last release and last push 2024-05-10**. Stated in the skill |
| `twiggy` 0.8.0 | **A Wasm code-size profiler** by its own README; the guideline lists it under binaries in general. The skill says it is not a tool for ELF. The `rustwasm/twiggy` repository URL redirects |
| `cargo-show-asm` 0.2.65 | Maintained. The old `cargo-asm` crate (2018) is a different tool; the skill warns |
| `cargo`, `build.rs`, `cc` 1.12.0, `bindgen` 0.73.2, `cxx` 1.0.205, `sccache` 0.20.1, `cargo-pgo` 0.3.0 | Confirmed |
| `xtask` | A convention (README of `matklad/cargo-xtask`), not a crate |
| rustc (HIR, THIR, MIR), LLVM and Cranelift backends | Confirmed; Cranelift is nightly-only |
| `lto`, `codegen-units = 1`, `target-cpu=native`, PGO, `#[inline(always)]`, `#[cold]` | Confirmed, with the costs stated |
| `core::hint::likely`/`unlikely` | **Unstable in 1.100** (feature `likely_unlikely`); `cold_path` is the stable tool since 1.95. The guideline lists them as if usable |
| `rustc_codegen_gcc` | README: work in progress; a `rustc-codegen-gcc` component appears in the rustup components history for current nightlies on x86-64 Linux. The exact `rustup component add` spelling was not verified and is not given |
| `mrustc` | Active; bootstraps rustc 1.90.0 per its README; not for everyday use |
| `std::arch`, `core::simd`, `wide` 1.7.1, `pulp` 0.22.3, `asm!`, `#[target_feature]` | Confirmed; `core::simd` is nightly-only |
| `#[repr(align(64))]`, `crossbeam_utils::CachePadded`, `core_affinity` 0.8.3, `affinity` 0.1.2, `nix::sched::sched_setaffinity` (nix 0.32.0) | Belong to other skills of the kit; SKILL.md points there. `affinity` was last published in 2021 and its repository URL redirects: for the final consistency pass |
| `cargo-zigbuild` 0.24.1 | Confirmed; Zig 0.17.1 is current |

## Errors found in the skill pack

`rust/rustc-basics` and its reference:

- `debug = true = full, 1 = line tables only`: level 1 is "limited"; line tables are
  `"line-tables-only"` (Cargo book).
- `panic = "abort"` "removes unwind tables": not what the Cargo or rustc book says; unwind
  tables have their own option (`-C force-unwind-tables`).
- `-C linker=lld|gold|mold`: the option takes the path of the linker driver, normally the C
  compiler (rustc book).
- "Custom profiles must inherit from dev or release": any profile can be the parent.
- "x86-64-v3: Broadwell and newer", "x86-64-v4: Cascade Lake and newer": unsourced and not
  how the levels are defined; replaced by the measured feature lists.
- `upx` offered as a size measure without its costs; not carried over.
- "Maximum performance" profile presented without any measurement requirement.

`rust/cargo-workflows` and its reference:

- nextest configuration shown as `nextest.toml`: the file is `.config/nextest.toml`.
- "Libraries: Cargo.lock in .gitignore": the Cargo FAQ no longer says that; `cargo new`
  tracks the lock file.
- `actions/cache@v3` and similar CI snippets: outside this skill, not carried over.

`rust/rust-build-times`:

- Timings report at `build/cargo-timings/`: it is `target/cargo-timings/cargo-timing.html`.
- `cargo tree --graph`: no such option in the manual page.
- Cranelift enabled with `RUSTFLAGS="-Zunstable-options"`: the README uses
  `cargo +nightly build -Zcodegen-backend` with `CARGO_PROFILE_DEV_CODEGEN_BACKEND`.
- `codegen-units = 16` as "maximise parallel codegen in dev": the dev default is 256.
- Unsourced figures: Cranelift "20-40% faster", LTO "+5-15%" and "+15-30%", linker speed
  ratios, "debug=1 saves 20-40%". None carried over.
- `debug = 1` described as "line tables"; `zld` recommended (not checked, not carried over).
- No mention that lld is already the default on x86-64 Linux since 1.90.

`rust/rust-cross` and its reference:

- Tier 1 list contains `x86_64-apple-darwin` (Tier 2 with host tools since 1.90) and omits
  `aarch64-pc-windows-msvc` (Tier 1 since 1.91).
- `avr-unknown-gnu-atmega328`: the target is `avr-none` in the 1.100 platform list.
- `wasm32-unknown-unknown` described as "No std".
- `cargo install cross`: the README installs from git; crates.io has 0.2.5 from 2023.
- cargo-zigbuild presented without its documented caveats.

`compilers/pgo`: C and C++ only; used as a checklist. Its BOLT option list matches the BOLT
README except `-reorder-functions=hfsort` described as "Hutch-sort". "PGO will likely help
5-30%" and "BOLT ... additional 5-15%" are unsourced.

`binaries/*`: "lld ... required for Clang LTO" (other linkers support LTO plugins);
gold recommended although deprecated in binutils 2.44; `readelf -d prog | grep GNU_RELRO`
(`GNU_RELRO` is a program header, shown by `-l`). `low-level-programming/simd-intrinsics`:
"`float32x8_t` = 8 floats (ARM SVE)" is not a NEON or SVE type name.
`computer-architecture/*`: unsourced cycle counts ("10-20+ cycles", "~4 cycles") and
`perf stat -e ...,stalls-frontend,stalls-backend` (not event names of `perf list`); nothing
carried over. `zig/zig-cross`: nothing carried over beyond the existence of
`zig cc` targets, which cargo-zigbuild's README confirms.

## Errors and outdated statements found in the books

- *Programming Rust* (2018): `cargo build` mapped to `[profile.debug]` (it is `dev`; a
  `debug` profile exists only since Cargo 1.99 and inherits `dev`); "Rust won't inline
  [across crates] unless it's generic or explicitly marked `#[inline]`" (outdated since
  Rust 1.75, and not true with LTO); `build = "build.rs"` shown as required (a `build.rs` in
  the package root is found automatically); an absolute path in `rustc-link-search` (the
  book itself flags it).
- *The Rust Programming Language* (2018): `opt-level` "with a range of 0 to 3" (also `"s"`
  and `"z"`).
- *Rust for C++ Developers* (2026): `cargo add cc --build` said to limit the crate to
  "development contexts"; it makes it a build-dependency. "`debug = true` ... does not alter
  the runtime performance" stated without qualification.
- *Speed Up Your Python with Rust* (2021): configuration in `.cargo/config` (still read, but
  `config.toml` is the documented form since Cargo 1.39).
- *Effective Rust* (2024): nothing wrong found in the passages read (features, build
  scripts and supply chain, bindgen, cross-compilation overview).

## Differences from the kit's own baseline, for the final consistency pass

- `advanced-rust-engineering/references/compiler-and-codegen.md` shows
  `[build] rustflags = ["-C", "target-cpu=native"]` as the way to set the CPU; this skill
  recommends a named level under `[target.<tuple>]` and explains why. Not a contradiction
  of fact, a stricter recommendation.
- The same file's dispatch example calls a `#[target_feature]` function after a per-call
  `is_x86_feature_detected!`; it then says to resolve once into a function pointer, which
  this skill shows in full. It enables only `avx2`: fine for its summing loop.

## Left unconfirmed

- Whether the rustup `llvm-tools` component of 1.100 contains `llvm-profgen`. The skill
  says it was not checked.
- The `rustup component add` name for the GCC backend. Not given in the skill.
- The effect of `--icf=safe` on a Rust binary. The skill says it was not measured.
- `LLVM_PROFILE_FILE` patterns and `llvm-profdata merge -weighted-input` with rustc: stated
  from Clang's manual through the kit's C++ edition, and marked so in the text.

## For the maintainer or the coordinator

- Root files: add the skill to `README.md`, `CHANGELOG.md`, `docs/roadmap.md` and
  `THIRD-PARTY-NOTICES.md` (same notices as the other round-3 skills: the MIT skill pack as
  consulted, five books as consulted).
- `advanced-rust-engineering/SKILL.md` and `compiler-and-codegen.md` could point to this
  skill.
- The examples follow rustfmt and default Clippy. They do not put `#[must_use]` on every
  pure function as `kit/.claude/rules/coding-style.md` asks; adding it changes no listing.
  Decide whether the examples should carry it.
- Rust 1.100.1 exists as of 2026-11-27; the kit's "current toolchain" statements say 1.100.

## Addendum (2026-11-30)

`profiles-and-flags.md`, `strip`: added that since Rust 1.77.0 Cargo strips debug information when the
profile requests none, and that 1.77.1 reverted this on Windows. Sources: Rust `RELEASES.md`, versions
1.77.0 ("Strip all debuginfo when debuginfo is not requested", cargo#13257) and 1.77.1 ("Revert
stripping debuginfo by default for Windows", cargo#13654). The Cargo book's profile page gives only the
`"none"` default.

## Final revision (2026-12-07)

An independent second read of every file of the skill (`SKILL.md`, `NOTICE.md` and the nine
references), against primary sources fetched on 2026-12-07 and the kit's `FACTS-RUST.md`.

### Changes, each with its source

| File | Was | Now | Source |
|---|---|---|---|
| `SKILL.md`, `references/profiles-and-flags.md` (5.2), `references/simd-and-asm.md` (table in section 1) | "The default x86-64 target allows SSE2 only" | Qualified to the default CPU of `x86_64-unknown-linux-gnu`; the Tier 1 x86-64 Windows targets add SSE3, `cmpxchg16b` and LAHF/SAHF since Rust 1.78; `rustc --print cfg --target` for other targets | `RELEASES.md` 1.78.0: "Enable CMPXCHG16B, SSE3, SAHF/LAHF and 128-bit Atomics in tier 1 Windows" (rust#120820) |
| `references/codegen-control.md` 1.1 | "The attribute can be written on a closure only where an attribute on a statement is allowed" | The Reference's own statement: it may be applied to closures and async blocks, of limited use because attributes on expressions are not yet supported | Reference, "Code generation attributes", `inline` |
| `references/pipeline-and-reading-output.md` 4.3 | `cargo asm ... best_bid 1  # the second of several matches` (asserts 0-based numbering) | "one of several matches, by its number in the list" | cargo-show-asm README: the index selects "specific function when there's several with the same name"; its numbering base was not confirmed, so it is no longer stated |
| same, section 3 | cargo-expand 1.0.127 | 1.0.129 (2026-12-01); README options unchanged | crates.io API; README |
| `references/lto-pgo-bolt.md` 2.2 | `PROFILES=/var/tmp/pgo/app` and `rm -rf` on it | `PROFILES="$PWD/target/pgo-profiles"`: absolute, as Cargo needs, and inside the build directory, so the clean-up deletes only build output; header sentence reworded to match | Kit rule: nothing outside the repo without the user (`kit/.claude/braniac/BRANIAC.md`) |
| same, section 3 | "whether the rustup `llvm-tools` component ... contains `llvm-profgen` was not checked" (open item of the first log) | It does not: `LLVM_TOOLS` in `src/bootstrap/src/core/build_steps/dist.rs` at tag 1.100.0 lists `llvm-profdata` and no `llvm-profgen`; take it from an LLVM 23 installation | Rust source at tag 1.100.0 (and the same list on `main`) |
| same, section 2.2 | `LLVM_PROFILE_FILE` and `llvm-profdata merge -weighted-input` "stated from Clang's manual ... not exercised with rustc" (open item) | Sourced to Rust and LLVM primary documents: the rustc book's "Instrument coverage" chapter documents `LLVM_PROFILE_FILE` with `%p`, `%h`, `%m` for the same runtime; LLVM's `llvm-profdata` guide documents `merge --weighted-input=<weight>,<file>` (integer weight of 1 or more) and `show --all-functions`. Still marked as not exercised | doc.rust-lang.org/rustc/instrument-coverage.html; llvm.org/docs/CommandGuide/llvm-profdata.html |
| same, Sources | Clang manual through the C++ kit | The two documents above and the Rust source file | as above |
| `references/simd-and-asm.md` (Miri under AVX2), `references/cross-compilation.md` (Miri on s390x) | `cargo +nightly miri test` with no toolchain note | Check `rustup toolchain list` first and run with `RUSTUP_AUTO_INSTALL=0`: since rustup 1.28.1 `cargo +nightly` otherwise installs a missing toolchain; installing nightly and `miri` is the user's step. Same wording as `kit/.claude/braniac/BRANIAC.md` | rustup `CHANGELOG.md`, 1.28.1 (2025-03-05): "Automatic install is enabled by default but can be opted out by setting `RUSTUP_AUTO_INSTALL` environment variable to `0`" |
| `references/build-system.md` | cc 1.12.0 (Playground cc 1.11.1); sccache 0.20.1 | cc 1.13.0 (2026-12-04; the Playground now carries it and the build script is Clippy-clean against it); sccache 0.21.0 (2026-12-04). The statements about each were re-checked against the new version's documentation: cc's `warnings`, `pic` (off for `windows-gnu` and bare metal), `emit_rerun_if_env_changed` (default `true`), `cargo_metadata`, `RUSTC_WRAPPER`; sccache's `docs/Rust.md` and `docs/Configuration.md` (linker-invoking crate types not cached, incremental crates not cached and `CARGO_INCREMENTAL=1` an error unless `SCCACHE_ALLOW_INCREMENTAL`, `SCCACHE_BASEDIRS`) | docs.rs cc 1.13.0 (`Build`); sccache repository docs; crates.io API |
| `references/cross-compilation.md` Sources | cc 1.12.0 | cc 1.13.0 | as above |
| `references/binary-size-and-linking.md` | "Built and run ... against object 0.39.1" | Records that the Playground listed object 0.39.1 and 0.40.0 on 2026-12-07 and the program ran again | Playground `/meta/crates`; run below |
| Examples in `pipeline-and-reading-output.md`, `codegen-control.md`, `simd-and-asm.md` | Public functions whose result is the only reason to call them had no `#[must_use]` (the open "for the maintainer" item of the first log) | `#[must_use]` added to the 32 such functions (`checked_get`; `unlikely`, `sum_until_zero`, both `lower_bound`s; `sum_to`, the three `gather`s, `sum_le_words`, `parse_header`; `CheckedIndices::new`, `gather_checked`; `total_generic`, `total_dyn`, `total_enum`, `known_target`; the four `sum_f32`/`sum_u32` kernels; `count_scalar`, `count_sse2`, `count_avx2`, `select`, `count_neon`, both `count`s; `sum_of_squares`; `widening_mul_asm`, `widening_mul`, `raw_ticks`). The attribute changes no generated code, so the listings stand | `kit/.claude/rules/coding-style.md` ("DO put `#[must_use]` ..."); BRIEF2's decision that examples follow the kit's rules; Clippy `must_use_candidate` (pedantic) |
| `SKILL.md` | "checked on 2026-11-27" | Adds the re-check of 2026-12-07 on stable 1.100.1 | this revision |

### Re-verified and found correct (in bulk)

- **Release facts** (`RELEASES.md`, 1.100.1): LLVM 23 in 1.99, 22 in 1.95, 21 in 1.91, 20 in 1.87;
  v0 mangling default in 1.97; lld default on `x86_64-unknown-linux-gnu` in 1.90; Tier 3 musl
  targets dynamic in 1.90; bundled musl 1.2.5 in 1.93; `-Cprofile-sample-use` stable in 1.100;
  the `debug` profile and "incremental off when `CI` is set" in Cargo 1.99; `build.build-dir` in
  1.91; `--remap-path-scope` in 1.95; `[lints.cargo]` and `unused_dependencies` (warn, group
  `style`, Cargo lints page) in 1.100; ARM ABI-changing `-C target-feature`/`target-cpu` values
  rejected in 1.100; an edition-2024 member's `default-features = false` on an inherited
  dependency honoured since Cargo 1.99; debug information stripped by default in 1.77.0 and the
  Windows revert in 1.77.1; frame pointers in std 1.79; AArch64 Linux non-leaf frame
  pointers 1.89; safe `#[target_feature]` 1.86; safe intrinsics 1.87; `select_unpredictable`,
  `as_chunks`, naked functions 1.88; AVX-512 features 1.89; `algebraic_*` 1.98; `cold_path` 1.95;
  `assert_unchecked` 1.81; `first_chunk` 1.77; PowerPC inline asm 1.95; LoongArch32 1.91;
  cross-crate inlining of small functions 1.75; `aarch64-pc-windows-msvc` Tier 1 in 1.91.
- **rustc book**, codegen options: `panic` values and the linking rule ("If any crate in the crate
  graph uses `abort`, the final binary ... must also use `abort`"), `immediate-abort`;
  `symbol-mangling-version` lists only `v0`; `tune-cpu` is `-Z` only; `split-debuginfo` defaults
  and support; `strip` values; the ThinLTO-against-fat sentence; `incremental` "not recommended
  for release builds"; `force-frame-pointers`; `target-feature` "unsafe"; `embed-bitcode` (std
  ships with embedded bitcode); `linker-features` and `link-self-contained` (only the `-lld` /
  `-linker` opt-outs stable, only on `x86_64-unknown-linux-gnu`). PGO chapter: the `perf record
  -b -e BR_INST_RETIRED.NEAR_TAKEN:uppp` command, `branches:u`, `--use_lbr=false`,
  `llvm-profgen` command, "mostly tested on x86-64 Linux", `-Zdebuginfo-for-profiling`
  unstable, `llvm-tools-preview` name and path, "usually works too",
  `-pgo-warn-missing-function`, cargo-pgo instrumentation-only, opt-level 2 or above.
  Linker-plugin LTO chapter: commands, fat-LTO flags, version rule, the table ending at Rust
  1.91-1.94 with Clang 21. Platform-support page: the seven Tier 1 host targets and their floors,
  `x86_64-apple-darwin` and the musl targets in Tier 2 with host tools.
- **Cargo book**: "Overrides and generics" including the opt-level 2/3 sharing sentence; profile
  defaults; `split-debuginfo` `unpacked` on macOS; build scripts (`cargo::` 1.77, `error` 1.84,
  `rustc-check-cfg` 1.80, re-run rules, `OUT_DIR` not cleaned, `warning` shown for path
  dependencies only, one package per `links`).
- **Reference**, code generation attributes: `inline` (trait default bodies, async `poll`, ignored
  with `no_mangle`/`export_name`), `cold`, `target_feature` (places not allowed, safety rules,
  `Fn` traits, no `inline(always)`, UB statement, the x86 implication table: `avx2` implies
  `avx`, which implies `sse4.2`; `popcnt`, `bmi1`, `lzcnt` imply nothing; `fma` implies `avx`).
- **Tools**: cargo-show-asm README (all options named, including `--callers-of`, and the
  `#[inline(never)]` advice); cargo-expand README; mrustc README (bootstraps 1.90.0); Cranelift
  README (SIMD and unwinding limits, rustup component); Rust Performance Book figures;
  sccache docs; rustup changelog.
- **Versions** (crates.io API and GitHub releases, 2026-12-07), unchanged since the first log:
  cargo-show-asm 0.2.65, cargo-asm 0.1.16 (2018), rustc-demangle 0.1.28, cargo-pgo 0.3.0,
  multiversion 0.9.2, wide 1.7.1, safe_arch 1.2.0, pulp 0.22.3, macerator 0.6.0,
  cargo-binutils 0.4.0, cargo-bloat 0.12.1 (2024-05-10), cargo-llvm-lines 0.4.48, twiggy 0.8.0,
  object 0.41.0, goblin 0.10.7, cargo-hakari 0.9.39, bindgen 0.73.2, cxx 1.0.205,
  cargo-udeps 0.1.61, cargo-machete 0.10.1, cargo-nextest 0.9.152, cross 0.2.5 (2023-02-04),
  cargo-zigbuild 0.24.1, cargo-dinghy 0.8.6, mold 3.0.0, wild 0.11.0, Zig 0.17.1.
- **Clippy** (clippy.rust-lang.org, stable list): every lint the skill names has the group it
  states.

### What was run (Rust Playground, stable 1.100.1, edition 2024)

| Block | Before the edits (debug build) | After the edits |
|---|---|---|
| `pipeline-and-reading-output.md` 1 | rustfmt unchanged, ran, Clippy clean | Same, debug and release |
| `codegen-control.md` 1 to 5 | rustfmt unchanged, ran, Clippy clean | Same, debug and release; block 3 (`get_unchecked`) clean under Miri with Stacked Borrows and Tree Borrows |
| `simd-and-asm.md` 1, 2, 3, 5 | rustfmt unchanged, ran, Clippy clean | Same, debug and release; block 2 clean under both Miri models (Miri takes the SSE2 path, as the text says); block 5 (`asm!`) not run under Miri (unsupported, as the text says) |
| `simd-and-asm.md` 4 (`std::simd`) | Fails on stable with E0554, as its first line says | On nightly 1.102.0 (2026-12-06): ran (`ok: 29`), Clippy clean, clean under both Miri models |
| `binary-size-and-linking.md` 1 | rustfmt unchanged, ran (printed the section sizes and the ten largest functions of the Playground binary), Clippy clean | Not edited |
| `build-system.md` 1 (`build.rs`) | rustfmt unchanged, Clippy clean with cc 1.13.0; run outside Cargo it panics at `CARGO_CFG_TARGET_ARCH`, which is expected: it is a build script | Not edited |
| `build-system.md` 2 (`xtask`) | rustfmt unchanged, Clippy clean; without arguments prints the usage line and exits with status 2, as written | Not edited |

Totals: 14 blocks; 12 programs run on stable (debug and, for the edited ones, release), one on
nightly, one build script linted; Miri on the 3 blocks with `unsafe` it can interpret (two
stable, one nightly), both aliasing models. `bash eng/check-kit.sh`: passes.

### Not settled, and outside this skill

- Nothing left unconfirmed in this skill's text. The `--icf=safe` effect stays marked "not
  measured" in the text, as before.
