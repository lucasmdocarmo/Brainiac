# Link-time optimisation, profile-guided optimisation and BOLT

Three ways to give the optimiser more than one crate and more than the source: LTO widens
what it sees, PGO tells it what actually runs, BOLT rearranges the finished binary. This
file gives the Rust commands, what each needs, and how they go wrong.

Checked on 2026-11-27 against the rustc book ("Profile-guided optimization",
"Linker-plugin-based LTO", "Codegen options"), the Cargo book, the cargo-pgo 0.3.0 README and
source, and the BOLT README in the LLVM repository, for Rust 1.100.0 (LLVM 23).
**Every command here is unexecuted**: this machine has no toolchain, and the pipelines need a
real program and workload. Run each step once by hand, and read its output, before automating
it. They install tools, write build and profile data and run the program: the user runs them.

`.claude/skills/advanced-rust-engineering/references/compiler-and-codegen.md` has the short
form of the PGO steps. How to prove that any of this helped is in `measuring-and-review.md`.

## 1. LTO in a Rust build

The profile key is in `profiles-and-flags.md` (section 2.3). What is specific to Rust:

- **Without LTO, a call into another crate is inlined only if the callee's body is available
  to the caller**: it is generic, it is marked `#[inline]`, or the compiler judged it small
  enough to export for inlining (Rust 1.75 and later). Everything else is a call. LTO removes
  that boundary for the whole dependency graph, the standard library included, because
  rustup ships the standard library with embedded bitcode for this purpose (rustc book,
  `embed-bitcode`).
- The cost is at the end of the build: the LTO step runs once for every binary of the
  workspace, and a release build spends most of its time there. Fat takes the longest (Cargo
  book).

### Cross-language LTO

`-C linker-plugin-lto` makes rustc emit LLVM bitcode in place of object code and leaves the
optimisation to the linker, which can then inline across the Rust and C or C++ boundary
(both sides compiled by LLVM-based compilers in the same mode).

```bash
# C or C++ built with Clang as a dependency of a Rust binary (rustc book)
clang -c -O2 -flto=thin -o clib.o clib.c
ar crus libxyz.a clib.o
RUSTFLAGS="-Clinker-plugin-lto -Clinker=clang -Clink-arg=-fuse-ld=lld" cargo build --release
```

- The default mode is thin; for fat, add `-C lto=fat` on the Rust side and `-flto=full` on
  the Clang side.
- The LLVM versions must fit. The rustc book's rule: use a linker plugin at least as new as
  the newest compiler involved, and best results come from rustc and Clang built on the same
  LLVM major version (`rustc -vV` prints it; 23 for Rust 1.100). Its table of known-good
  pairs ends at Rust 1.91 to 1.94 with Clang 21.
- A C dependency built by the `cc` crate needs `CC=clang` and `CFLAGS=-flto=thin` in the
  environment for its objects to take part.
- This is the answer to "a tiny C function called from a Rust hot loop is never inlined". It
  ties the build to matching Clang and lld versions; weigh that against writing the function
  in Rust.

## 2. PGO with instrumentation

### 2.1 What the profile changes

The profile gives execution counts for the code and says which branches were taken and
which functions were called. The rustc book names what it informs: "inlining, machine-code
layout, register allocation, etc." It recommends `-C opt-level=2` or above for PGO.

### 2.2 The steps (rustc book, "A Complete Cargo Workflow")

```bash
TARGET=x86_64-unknown-linux-gnu
PROFILES="$PWD/target/pgo-profiles" # absolute (Cargo runs rustc in several directories), inside the build directory

# 0. no data left over from an earlier session
rm -rf "$PROFILES"

# 1. instrumented build. --target keeps the flag away from build scripts and proc macros.
RUSTFLAGS="-Cprofile-generate=$PROFILES" \
    cargo build --release --locked --target "$TARGET"

# 2. training: run the instrumented binary on representative input. Each process writes
#    or updates default_<id>.profraw in $PROFILES when it exits.
./target/$TARGET/release/app --replay training/session-a.capture
./target/$TARGET/release/app --replay training/session-b.capture

# 3. merge the raw files into the indexed format
llvm-profdata merge -o "$PROFILES/merged.profdata" "$PROFILES"

# 4. optimised build with the profile, all other flags unchanged
RUSTFLAGS="-Cprofile-use=$PROFILES/merged.profdata -Cllvm-args=-pgo-warn-missing-function" \
    cargo build --release --locked --target "$TARGET"
```

`app` and `--replay` stand for the program and its way of taking a workload.

- **`--target` is not optional.** Without it, `RUSTFLAGS` reach build scripts and procedural
  macros (they share the host's artifacts), which then write profiles of the build itself
  into the directory.
- **`llvm-profdata` must understand rustc's profile format.** The rustup component
  (`llvm-tools`; the rustc book and cargo-pgo call it by its older name
  `llvm-tools-preview`) installs a matching one under
  `~/.rustup/toolchains/<toolchain>/lib/rustlib/<target-triple>/bin/`, not on `PATH`. The
  rustc book says a recent LLVM's tool "usually works too"; "usually" is not a pipeline.
- **A profile file that does not exist stops the build.** rustc 1.100.0 answers
  `-Cprofile-use=<missing path>` with "error: file ... passed to `-C profile-use` does not
  exist" (tried on Compiler Explorer; the same for `-C profile-sample-use`). A profile that
  exists but is stale or was recorded from other code does **not** stop it.
- **`-Cllvm-args=-pgo-warn-missing-function`** makes LLVM warn about functions that have no
  profile data; by default it is silent, and a stale profile then simply produces a build
  that is optimised less than intended, which nobody notices.
- **`RUSTFLAGS` replaces the `rustflags` of `.cargo/config.toml`** (`profiles-and-flags.md`,
  section 4). If the project sets `-C target-cpu` there, both builds above lose it. Repeat
  the project's flags in `RUSTFLAGS`, or use cargo-pgo with `[target.<triple>] rustflags`,
  which it merges.
- **The counters are plain memory increments.** The instrumented `checked_get` of
  `pipeline-and-reading-output.md` starts with `inc qword ptr [rip + .L__profc_...]`
  (rustc 1.100.0, x86-64): no `lock` prefix. Two threads that execute the same code at the
  same moment can therefore lose counts. That is an inference from the instruction, not a
  documented statement; for a heavily threaded training run, check that the counts of the
  hot functions are plausible (`llvm-profdata show --all-functions`).
- **The instrumented binary is slower and writes files at exit.** A service that never exits
  cleanly writes nothing: give it a shutdown path for training runs. It is not a production
  binary.
- A profile describes the code it was recorded from. Where a function has changed so that
  its data no longer fits, LLVM compiles it without a profile (that is what the warning
  above reports). Regenerate the profile in the release pipeline, from the same commit.

The output file name is set with the `LLVM_PROFILE_FILE` environment variable of LLVM's
profiling runtime: the rustc book documents it (in its "Instrument coverage" chapter, which
uses the same runtime) with the patterns `%p` (process id), `%h` (host name) and `%m` (a
signature of the binary, for merging runs of the same binary into one file). LLVM's
`llvm-profdata` manual documents `merge --weighted-input=<weight>,<file>` for giving one
workload more weight (an integer of 1 or more; other inputs count once). Neither was
exercised here.

### 2.3 cargo-pgo (0.3.0)

A Cargo subcommand that performs the same steps and keeps the profiles under `target/`.

```bash
cargo pgo info              # checks rustc, llvm-profdata and, for BOLT, llvm-bolt
cargo pgo build             # instrumented build (adds --release itself)
./target/x86_64-unknown-linux-gnu/release/app --replay training/session-a.capture
cargo pgo optimize          # optimised build from the gathered profiles
```

`cargo pgo run`, `cargo pgo test` and `cargo pgo bench` build and execute in one step. The
README advises against relying on tests for training "unless your test suite is really
comprehensive", and warns that a binary optimised for one workload and run on a
substantially different one may not benefit or may be slower. The rustc book notes that
cargo-pgo supports instrumentation PGO only.

### 2.4 The profile decides the result

- **Train on what must be fast, not on what is easy to run.** A replay of recorded
  production traffic through the real binary is the standard to aim for. Unit tests and
  micro-benchmarks exercise error paths and tiny inputs in the wrong proportions.
- **A latency-critical path that is rare in the training data is treated as unlikely**: it
  is the code that loses the inlining and layout decisions. If the path that matters is
  the rare one (the reaction to a market event, the failover), the training workload must
  over-represent it, or that function should be excluded from what the profile may demote.
  Check the result in the assembly (`cargo asm`) of that function.
- **Keep the profile with the build**: same commit, same flags, stored as an artifact.
  rustc refuses a missing profile file by itself; that the file belongs to this commit is
  for the pipeline to check.

## 3. PGO from samples

No instrumented binary: a sampling profiler records the optimised program, in production if
need be, and a converter turns the samples into a profile.

**`-C profile-sample-use=<file>` is stable since Rust 1.100.0.** The rustc book's cycle:

```bash
# 1. the binary to profile: optimised, with line tables
RUSTFLAGS="-Cdebuginfo=line-tables-only" cargo build --release --target x86_64-unknown-linux-gnu

# 2. sample taken branches with the last-branch record
perf record -b -e BR_INST_RETIRED.NEAR_TAKEN:uppp -- ./target/x86_64-unknown-linux-gnu/release/app --replay day.capture

# 3. convert (LLVM's tool; `create_llvm_prof` from the AutoFDO project is the alternative)
llvm-profgen --binary=./target/x86_64-unknown-linux-gnu/release/app --perfdata=perf.data --output=app.prof

# 4. rebuild with the same debug-information setting and the profile
RUSTFLAGS="-Cdebuginfo=line-tables-only -Cprofile-sample-use=$PWD/app.prof" \
    cargo build --release --target x86_64-unknown-linux-gnu
```

What the rustc book says about it, and what follows:

- The samples are mapped to source through DWARF line tables, so both builds need the same
  debug-information options.
- `-Zdebuginfo-for-profiling` improves that mapping (it tells apart blocks that share a
  source line). **It is still unstable in 1.100** (rustc 1.100.0 rejects the `-Z` flag on
  the stable channel), so a stable build works without that extra information.
- `perf record -b` needs branch records (LBR on Intel; the book suggests `branches:u` when
  the named event is not available). Without `-b`, `create_llvm_prof --use_lbr=false` works
  with poorer data. Virtual machines often do not expose branch records.
- Instrumentation profiles and sample profiles are different formats with no converter
  between them: `-Cprofile-generate` goes with `-Cprofile-use`, samples go with
  `-Cprofile-sample-use`.
- The book's own caveat: sample-based PGO in rustc "is mostly tested on x86-64 Linux".
- `llvm-profgen` is an LLVM tool that the rustup `llvm-tools` component does **not** ship:
  the component's tool list in the Rust 1.100.0 source (`LLVM_TOOLS` in
  `src/bootstrap/src/core/build_steps/dist.rs`) has `llvm-profdata` but no `llvm-profgen`.
  Take it from an LLVM 23 installation.

The attraction is the loop: profile the build that is in production, feed the next build.
The cost is a coarser profile and a pipeline with more moving parts than instrumentation.
Start with instrumentation PGO; move to samples when an instrumented run cannot reproduce
production.

## 4. BOLT

BOLT (in the LLVM project) rewrites a linked x86-64 or AArch64 ELF binary: it disassembles
it, reorders basic blocks and functions from a profile, splits cold parts away and writes a
new file. It works after the compiler and the linker, so it can also improve the layout of
code that PGO never saw as source, such as the precompiled standard library.

Requirements, from its README:

- **Relocations kept at link time**: `--emit-relocs` (`-q`). Without them BOLT can reorder
  only inside functions. For rustc: `-C link-arg=-Wl,--emit-relocs` (rustc passes `link-arg`
  to the C compiler driver, hence `-Wl,`).
- **An unstripped symbol table.** `strip = "symbols"` or `strip = true` in the profile makes
  the binary unusable for BOLT; the cargo-pgo README repeats the warning.
- A profile taken with branch records (`perf record -e cycles:u -j any,u`, converted with
  `perf2bolt`), or, where `perf` is not available, BOLT's own instrumentation.

With cargo-pgo, which calls BOLT "experimental" and uses the instrumentation route:

```bash
cargo pgo build                       # PGO: instrumented build
./target/x86_64-unknown-linux-gnu/release/app --replay training/session-a.capture
cargo pgo bolt build --with-pgo       # PGO-optimised, then instrumented by BOLT
./target/x86_64-unknown-linux-gnu/release/app-bolt-instrumented --replay training/session-a.capture
cargo pgo bolt optimize --with-pgo    # writes app-bolt-optimized
```

Read from cargo-pgo's source on the day of the check (main branch): it adds
`-Clink-args=-Wl,-q` to the build itself, and by default runs `llvm-bolt` with
`-reorder-blocks=ext-tsp -reorder-functions=hfsort -split-functions=2 -split-all-cold
-jump-tables=move -split-eh -icf=1 -update-debug-sections -dyno-stats` among others.
`llvm-bolt` and `merge-fdata` must be installed separately: the cargo-pgo README has them
built from the LLVM sources or downloaded from LLVM's releases, and recommends its Docker
image.

What to know before adopting it:

- **BOLT rewrites machine code.** The artifact that is tested must be the rewritten one: run
  the whole test suite and the latency benchmark on `app-bolt-optimized`, not on its input.
- The profile must come from the same binary that is rewritten.
- `-dyno-stats` prints taken branches and executed instructions before and after, from the
  profile. It is a model, not a measurement, but a layout change that does not move those
  numbers will not move the latency either.
- `readelf -S app | grep bolt` (or `readelf -p .note.bolt_info app`) shows whether a binary
  went through BOLT.
- The effect is on the front end: instruction-cache and iTLB misses, taken branches. A
  program whose time goes into data-cache misses or system calls gains nothing.

## 5. Order of adoption

1. A release profile that is understood: `opt-level`, the target CPU, `codegen-units`
   (`profiles-and-flags.md`).
2. LTO, thin and fat compared.
3. Instrumentation PGO with a training workload that the team would defend as
   representative.
4. BOLT, when a profile of the PGO build still shows front-end stalls.

Each step adds build time, a moving part in the pipeline and a way for the shipped binary to
differ from the one that was reasoned about. Each stays only with a measurement on the real
workload (`measuring-and-review.md`). The Rust Performance Book gives "10-20% or more" for
LTO and "10% or more" for PGO without naming a program or hardware: a reason to try, not a
number to promise.

## Sources

- rustc book: "Profile-guided optimization" (both workflows, `llvm-profdata` location,
  `-pgo-warn-missing-function`, sampling caveats, cargo-pgo note), "Linker-plugin-based LTO"
  (commands, version table), "Codegen options" (`lto`, `embed-bitcode`, `linker-plugin-lto`,
  `profile-generate`, `profile-use`, `profile-sample-use`, `link-arg`).
- Rust 1.100.0 release notes: "Stabilize `-Cprofile-sample-use`"; 1.75: cross-crate inlining
  of small functions.
- Cargo book: "Profiles" (`lto`), "Configuration" (`build.rustflags` and `--target`).
- cargo-pgo 0.3.0: README; `src/bolt/mod.rs` and `src/bolt/optimize.rs` (main branch,
  2026-11-27).
- LLVM: `bolt/README.md`; the `llvm-profdata` command guide (`merge --weighted-input`,
  `show --all-functions`). rustc book, "Instrument coverage" (`LLVM_PROFILE_FILE`).
- Rust 1.100.0 source, `src/bootstrap/src/core/build_steps/dist.rs` (`LLVM_TOOLS`: the tools
  in the `llvm-tools` component).
- rustup book, "Components" (`llvm-tools`).
- The Rust Performance Book, "Build Configuration" (the two quoted figures).
- Compiler Explorer, rustc 1.100.0: the error for a missing profile file, the instrumented
  listing, and the rejection of `-Z` flags on the stable channel (recorded in the kit's
  review log).
