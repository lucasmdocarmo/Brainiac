---
name: rust-compiler-codegen-build
description: The Rust compiler, its generated code and the build, for latency-critical work - the rustc pipeline (HIR, THIR, MIR, monomorphisation, LLVM) and the Cranelift, GCC and mrustc alternatives; reading macro expansion, MIR, LLVM IR and assembly with --emit, cargo-show-asm, cargo-expand and Compiler Explorer; every Cargo profile key (opt-level, lto, codegen-units, panic, debug, strip, split-debuginfo, incremental, overflow-checks, overrides), RUSTFLAGS against config files, target-cpu, x86-64 levels and why native is a deployment decision; LTO, PGO from instrumentation and from samples, cargo-pgo and BOLT; inlining, cold paths, std::hint, bounds-check elision with assembly evidence, get_unchecked, generics against dyn, target_feature and run-time dispatch, multiversion; auto-vectorisation, std::arch intrinsics, portable SIMD crates and asm!; binary size tools, the object and goblin crates, symbol mangling, linkers (lld, mold), static linking with musl; workspaces, feature unification, build scripts, cc, bindgen, cxx, xtask, sccache, build timings, nextest, hakari and reproducible builds; cross compilation with rustup targets, cross, cargo-zigbuild, cargo-dinghy and QEMU runners. Use when choosing or reviewing build profiles and compiler flags, when asking what a function compiles to or why it was not inlined or vectorised, when adding SIMD, PGO, BOLT or a build script, when a build is slow or a binary is large, or when building for another target.
---

# Rust compiler, code generation and build

What rustc turns the source into, how to see it, how to steer it, and how to build the
result so that the binary that ships is the one that was measured. Depth is in the files
under `references/`; this page is the map and the rules.

Facts were checked on 2026-11-27 against primary documentation for Rust and Cargo 1.100.0
(LLVM 23; Rust 1.100.1, a library fix, was released that day) and the tool versions named in
each file, and re-checked on 2026-12-07 (versions updated where a tool had moved on; every
example built, linted and, where it can run there, run again on the Playground's stable
1.100.1). Every Rust example is a complete program that was built and run on the Rust
Playground with stable 1.100.0 and is clean under Clippy 0.1.100; the exceptions say so next
to the block. Assembly statements come from rustc 1.100.0 on Compiler Explorer and are
labelled with their flags. **Shell commands and build pipelines were checked against the
manuals and not executed.**

Before acting: the repo's own profiles, flags, toolchain and `rust-version` win
(`.claude/brainiac/BRAINIAC.md`). A change to a profile or a compiler flag is its own proposal
with numbers (`.claude/rules/rust/performance.md`). `unsafe` needs a `// SAFETY:` comment, a Miri
run and a measured reason (foundation 1 of `.claude/brainiac/rust.md`). Installing a tool,
a target or a toolchain component, and anything that writes outside the repository, is the
user's step.

## Which file to read

| Question | File |
|---|---|
| What happens between source and object file? Which backends exist? How do I see the expanded macros, the MIR, the LLVM IR, the assembly of one function? Why is my function missing from the output? What are `_R...` symbol names? | `references/pipeline-and-reading-output.md` |
| What does each profile key do and cost? Where do compiler flags go, and which setting wins? Which target CPU, which x86-64 level? | `references/profiles-and-flags.md` |
| LTO thin or fat, cross-language LTO, PGO from instrumentation or from `perf` samples, `cargo-pgo`, BOLT | `references/lto-pgo-bolt.md` |
| `#[inline]`, `#[cold]`, `std::hint`, bounds checks, `get_unchecked`, generics or `dyn`, `#[target_feature]`, run-time dispatch, `multiversion` | `references/codegen-control.md` |
| Why did this loop not vectorise? `std::arch` intrinsics, `std::simd`, `wide`, `pulp`, `macerator`, `asm!` | `references/simd-and-asm.md` |
| What is in the binary and why is it large? `cargo-bloat`, `cargo-llvm-lines`, `cargo-binutils`, `twiggy`, `object`, `goblin`; which linker; static linking and musl | `references/binary-size-and-linking.md` |
| Workspaces, features, `build.rs`, `cc`, `bindgen`, `cxx`, `xtask`, `sccache`, build timings, `cargo-nextest`, `cargo-hakari`, reproducible builds | `references/build-system.md` |
| Targets and tiers, `rustup target add`, linkers, `cross`, `cargo-zigbuild`, `cargo-dinghy`, QEMU runners | `references/cross-compilation.md` |
| How to prove a gain; the review checklist | `references/measuring-and-review.md` |

Related subjects that live elsewhere in the kit:

| Subject | Where |
|---|---|
| The short form of this skill, and `const` evaluation, aliasing, panics | `.claude/skills/advanced-rust-engineering/references/compiler-and-codegen.md` |
| Benchmark harnesses, coordinated omission, HdrHistogram, CI gates | `.claude/skills/advanced-rust-engineering/references/performance-tuning.md` |
| Cache lines, `#[repr(align)]`, `CachePadded`, `perf c2c` | `.claude/skills/rust-lock-free-concurrency/references/false-sharing.md` |
| Thread affinity, scheduler and kernel settings | `.claude/skills/advanced-rust-engineering/references/schedulers-and-os.md` |
| Allocators, data layout, huge pages | `.claude/skills/rust-memory-allocators/SKILL.md` |
| What an atomic operation compiles to on x86-64 and AArch64 | `.claude/skills/rust-lock-free-concurrency/references/memory-model-and-atomics.md` |

## What the compiler and the build cost on a hot path

- **A call that was not inlined.** Across crates a non-generic function is a real call
  unless it is small, marked `#[inline]`, or the build uses LTO. The call itself is cheap;
  what is lost is everything the optimiser could have done with the body in view.
- **A check that stayed in a loop.** A bounds or overflow check is a never-taken branch, but
  the possible panic is a side exit that can keep the loop from being vectorised.
- **Code spread thin.** Monomorphised copies, heavy inlining and cold code between hot code
  cost instruction-cache and iTLB misses. Layout is what PGO and BOLT change.
- **A narrow baseline.** The default CPU of `x86_64-unknown-linux-gnu` allows SSE2 only: no
  AVX, no `popcnt` (the Tier 1 x86-64 Windows targets add SSE3, `cmpxchg16b` and LAHF/SAHF
  since Rust 1.78; neither has AVX or `popcnt`).
- **A branch the predictor cannot learn.** Data-dependent branches in searches and
  filters; a conditional move or a vector compare removes them.
- **A dynamic call in an inner loop.** The indirect jump is the small part; the lost
  inlining is the large one.
- **A binary different from the one that was measured.** Feature unification, a `RUSTFLAGS`
  that replaced the config file, `target-cpu=native` on another build machine, a stale PGO
  profile.

## Rules

**See before you steer**

- **Read the assembly of the hot function with production's profile and target CPU** before
  changing it and after. `cargo asm`, or Compiler Explorer with `--edition=2024 -C
  opt-level=3` for a snippet.
- **Mark the function `#[inline(never)]` to read it**, and remove the attribute again if it
  was only for reading. A small public function may otherwise have no code of its own.
- **Ask LLVM why**: `-C remark=loop-vectorize -C debuginfo=1` prints why a loop was or was
  not vectorised.
- **Describe what was observed, with compiler version and flags.** An observation about
  generated code holds for that compiler and those flags.

**Profiles and flags**

- **Profiles are read from the workspace root only.** A library cannot set its own
  optimisation.
- **One change at a time, each with its measurement**: `codegen-units = 1`, then thin and
  fat LTO compared, then PGO.
- **`panic = "abort"` is a decision about failure behaviour**, and only then about code.
- **Keep line tables in what ships** (`debug = "line-tables-only"`, split out if size
  matters) and do not strip symbol names from a binary that will be profiled.
- **`RUSTFLAGS` replaces the `rustflags` of config files; `[target]` entries replace
  `[build]`.** They are never merged. Put flags in the repository's `.cargo/config.toml`
  under `[target.<tuple>]`.
- **Pass `--target` whenever flags must not reach build scripts and procedural macros**:
  target CPU, PGO, sanitizers.
- **The target CPU is a named level or model that every production host satisfies**,
  written in the repository. `native` is for a benchmark on the machine that runs it.

**Profile-guided builds**

- **The training workload decides the result.** Replay production-shaped input, and make
  sure the rare path that must be fast is in it.
- **rustc stops on a missing profile file, not on a stale one.** Record the profile from
  the commit that is built, and pass `-Cllvm-args=-pgo-warn-missing-function` so that
  functions without data are reported.
- **Test and benchmark the final artifact**, after PGO and after BOLT.
- **Keep a build without the profile** to tell a source regression from a profile one.

**Source-level control**

- **No attribute by default.** `#[inline]` for small non-generic functions of a library
  that a profile shows as calls; `#[inline(always)]` only with assembly evidence; `#[cold]`
  and `#[inline(never)]` on error and slow paths.
- **`std::hint::likely` and `unlikely` are unstable in 1.100.** Use `cold_path()` (1.95) in
  the rare arm. Every hint is an unverified claim about the workload: keep it only with a
  measurement.
- **`select_unpredictable` is a request, not a guarantee.** On x86-64 it gave a conditional
  move here, on AArch64 a branch. Check the target you deploy to.
- **Remove bounds checks safely first**: iterate, reslice once, assert once, or put the
  bound in the type. `get_unchecked` only when the index is data, the cost is measured, and
  a type establishes the proof.
- **Generic in the inner loop, `dyn` at the edges, an enum for a closed set.** Keep generic
  shells thin over non-generic bodies.
- **A `#[target_feature]` function lists every feature it uses** (AVX2 does not imply
  POPCNT or FMA), contains the whole loop, and is reached through a pointer chosen once
  after detecting every listed feature.
- **Keep a scalar implementation** as the test oracle and the fallback of every vector
  kernel.
- **`asm!` last.** Check first that plain Rust does not already compile to the instruction.

**Build**

- **Features are additive**; a feature that selects an implementation will be switched on
  by someone else's dependency. Check the enabled set with `cargo tree -e features`.
- **Build the release artifact with the package selection that was tested**, or unify
  features with a workspace-hack crate.
- **A build script emits `rerun-if` lines, writes only to `OUT_DIR`, reads the target from
  `CARGO_CFG_*`, and uses no network.**
- **Release builds use `--locked`, a pinned toolchain and flags from the repository.**
- **A cross-built artifact is tested on the target architecture and benchmarked on real
  hardware.** Emulation says nothing about time.

## How to see it

The user runs these; each is explained in the file named.

| Question | Tool | File |
|---|---|---|
| What does this function compile to? | `cargo asm -p <crate> --lib <path>`; Compiler Explorer | `references/pipeline-and-reading-output.md` |
| What did the macro generate? | `cargo expand <path>` | `references/pipeline-and-reading-output.md` |
| What does a target CPU setting enable? | `rustc --print cfg -C target-cpu=<name>` | `references/profiles-and-flags.md` |
| Why did the loop not vectorise? | `-C remark=loop-vectorize -C debuginfo=1` | `references/simd-and-asm.md` |
| Which functions can panic? | `cargo asm --lib --callers-of panic` | `references/codegen-control.md` |
| Which generics generate the most code? | `cargo llvm-lines --release` | `references/binary-size-and-linking.md` |
| What fills `.text`? | `cargo bloat --release --crates`; `cargo size --release -- -A` | `references/binary-size-and-linking.md` |
| Which features are on, and who enabled them? | `cargo tree -e features -i <crate>` | `references/build-system.md` |
| Where does build time go? | `cargo build --release --timings` | `references/build-system.md` |
| Is the front end the bottleneck? Did the change move the counters? | `perf stat -r 10 -e instructions,cycles,branches,branch-misses,L1-icache-load-misses,iTLB-load-misses`; `perf stat --topdown` | `references/measuring-and-review.md` |
| Where inside the function is the time? | `perf annotate --stdio -s <symbol>` | `references/measuring-and-review.md` |
| Did it help the tail? | An HDR histogram at the production rate: p50 to p99.99 and the maximum | `references/measuring-and-review.md` |

## What this costs

- **Build time.** `codegen-units = 1`, fat LTO and PGO each lengthen the release build, on
  every build. Keep a quicker profile for everyday work and benchmark the one
  that ships.
- **Portability.** A raised target CPU and `panic = "abort"` change where and how the
  binary runs.
- **Moving parts.** A profile-guided build depends on a workload, a profile file and extra
  tools, each of which can go stale or missing.
- **Fragility.** Anything that depends on how a compiler version optimises (a hint, a
  hand-shaped loop, a size limit for inlining) can change with the next release. The
  latency benchmark is the only regression test for it.
- **Safety.** `get_unchecked`, `assert_unchecked`, an `unsafe` call of a feature function
  and `asm!` turn a checked failure into undefined behaviour. Each needs its proof, Miri
  where Miri can run it, and the number that justified it.
- **Evidence is partial.** A listing shows one function with one set of flags; a benchmark
  one workload on one machine. Say which.
