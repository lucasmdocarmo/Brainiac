# Profiles, compiler flags and the target CPU

Every key of a Cargo profile that changes the generated code, what each costs, where compiler
flags may be set and which setting wins, and how to choose the instruction set a binary may
use.

Checked on 2026-11-27 against the Cargo book ("Profiles", "Configuration", "Build cache") and
the rustc book ("Codegen options") for Rust and Cargo 1.100.0. Statements marked "measured"
come from rustc 1.100.0 on Compiler Explorer, x86-64, `-C opt-level=3`, on that day. Nothing
here was benchmarked: no setting below comes with a speed figure, because none can be given
without the program and the workload.

The baseline is `.claude/skills/advanced-rust-engineering/references/compiler-and-codegen.md`
("Release profile for a hot-path binary"). This file goes through all keys.
`.claude/rules/rust/performance.md` applies: a profile change in an existing repository is its own
proposal with numbers, never a side effect.

## 1. Where profiles live and which one runs

- **Cargo reads `[profile.*]` only from the manifest at the workspace root.** Profile tables
  in a member crate or in a dependency are ignored. A library cannot choose how it is
  optimised; the final binary's workspace does.
- A config file (`[profile.<name>]` in `.cargo/config.toml`), an environment variable
  (`CARGO_PROFILE_<NAME>_<KEY>`, for example `CARGO_PROFILE_RELEASE_LTO=fat`) or
  `--config 'profile.release.lto="fat"'` overrides the manifest. This is how a CI job or a
  one-off experiment changes a profile without editing `Cargo.toml`.
- Built-in profiles: `dev` (`cargo build`, `run`, `check`), `release` (`--release`,
  `cargo install`), `test` (inherits `dev`), `bench` (inherits `release`). Cargo 1.99 added a
  fifth, `debug`, which inherits `dev` and is identical to it today; the release notes say it
  prepares a later change of `dev`.
- A custom profile must name its parent with `inherits`. Its output goes to
  `target/<profile-name>/`.

```toml
# Cargo.toml at the workspace root
[profile.release]
debug = "line-tables-only"     # file and line for profilers and backtraces

[profile.production]           # cargo build --profile production
inherits = "release"
lto = "fat"
codegen-units = 1
panic = "abort"                # a behaviour change: section 2.5

[profile.profiling]            # what `perf` and flame graphs should be run on
inherits = "production"
debug = "full"
strip = "none"
```

Keep the benchmark and profiling builds on the same code-generation settings as the build
that ships. A flame graph of `release` says little about a `production` binary built with
fat LTO.

Defaults (Cargo book):

| Key | `dev` | `release` |
|---|---|---|
| `opt-level` | 0 | 3 |
| `debug` | `true` (full) | `false` |
| `strip` | `"none"` | `"none"` |
| `debug-assertions` | `true` | `false` |
| `overflow-checks` | `true` | `false` |
| `lto` | `false` | `false` |
| `panic` | `"unwind"` | `"unwind"` |
| `incremental` | `true` | `false` |
| `codegen-units` | 256 | 16 |
| `rpath` | `false` | `false` |

## 2. The keys

### 2.1 `opt-level`

`0`, `1`, `2`, `3`, `"s"` (size) and `"z"` (size, and loop vectorisation off). The Cargo book
warns that the results can surprise: 3 can be slower than 2, and `"s"` or `"z"` are not
always smaller.

- For a latency-critical service the candidates are 3 and 2. Level 3 inlines and unrolls
  more, which makes the code larger; whether that helps depends on how much of the
  instruction cache the hot path already fills. Measure both when the front end is the
  suspect (`measuring-and-review.md`).
- `"s"` and `"z"` are for size-constrained targets. `"z"` disables the loop vectoriser, which
  on numeric hot paths is usually the wrong trade.

### 2.2 `codegen-units`

The maximum number of pieces a crate is split into for parallel code generation. Default 16
for a non-incremental build, 256 for an incremental one. Both books say the same thing: more
units compile faster and "may produce slower code", because the optimiser works on one unit
at a time and cannot inline across units unless LTO joins them again.

`codegen-units = 1` gives the optimiser the whole crate at once and makes the build
deterministic in its partitioning. Cost: no parallel code generation inside a crate.

### 2.3 `lto`

| Value | What rustc does |
|---|---|
| `false` (default) | "Thin local LTO": ThinLTO across the codegen units of **each crate separately**. Nothing crosses a crate boundary. Not done when `codegen-units = 1` or `opt-level = 0` |
| `"off"` | No LTO at all, not even inside a crate |
| `"thin"` | ThinLTO across **all crates** of the dependency graph. The Cargo book: similar to fat, in substantially less time |
| `true` or `"fat"` | All crates merged into one module and optimised together |

- The rustc book says thin LTO achieves gains "similar to fat" in much less time, and that
  for large projects such as the compiler itself ThinLTO "can even result in better
  performance than fat LTO". So fat is not automatically the fastest code: compare both.
- With `lto = "fat"` and no `codegen-units` setting, rustc still uses 16 units before the
  merge. The combination `lto = "fat"` with `codegen-units = 1` is the widest view.
- What LTO buys on a hot path is inlining across crates: a small accessor in a dependency
  that is neither generic nor `#[inline]` is otherwise a real call
  (`codegen-control.md`).
- Costs: link time and memory; `"fat"` the most. A failure appears at the very end of the
  build. Details and the cross-language form are in `lto-pgo-bolt.md`.

### 2.4 `debug`, `split-debuginfo`, `strip`

Debug information does not change the instructions that run; it changes file size, build
time and what tools can tell you.

| `debug` value | Content |
|---|---|
| `false`, `0`, `"none"` | Nothing (release default) |
| `"line-tables-only"` | File and line for each instruction: enough for backtraces and for a profiler to attribute samples to lines |
| `1`, `"limited"` | Line tables plus module-level information, without types and variables |
| `true`, `2`, `"full"` | Everything a debugger needs (dev default) |

(The named values need Cargo 1.71 or later. `"line-directives-only"` exists for the NVPTX
targets.)

- **Ship with at least `"line-tables-only"` available somewhere.** A production binary
  without line tables turns every profile and every crash report into addresses.
- `split-debuginfo` moves the information out of the executable: `"off"` (in the binary; the
  rustc default on ELF targets), `"packed"` (one file: `.dwp` on Linux, `.dSYM` on macOS,
  `.pdb` on Windows MSVC, where it is the default), `"unpacked"` (per object: `.dwo` on
  Linux). All three are supported on Linux and Apple targets.
- `strip`: `"none"`, `"debuginfo"`, `"symbols"` (`true` means `"symbols"`). The rustc book is
  blunt about `"symbols"`: on platforms that use the symbol table for backtraces and
  profiling it can make traces "incomprehensible", and anything that wants crash reports
  should avoid it. It also breaks BOLT (`lto-pgo-bolt.md`). `"debuginfo"` keeps function
  names. The `"none"` default in the table is not the whole story: since Rust 1.77.0 Cargo strips
  debug information when the profile requests none (`debug = 0`, as `release` has), so a release
  binary carries no DWARF unless `debug` is raised; 1.77.1 reverted this on Windows (Rust release
  notes for 1.77.0 and 1.77.1, cargo pull requests 13257 and 13654). The Cargo book's profile
  page does not mention it.
- `-C force-frame-pointers=yes` (a rustc flag, not a profile key) makes stack walking by
  frame pointer possible for `perf record --call-graph fp` at the cost of one register. The
  standard library itself is built with frame pointers since Rust 1.79, and AArch64 Linux
  targets keep non-leaf frame pointers by default since 1.89.

### 2.5 `panic`

`"unwind"` or `"abort"`. Unwinding runs destructors up the stack and lets
`std::panic::catch_unwind` stop it; aborting ends the process.

- **It is a behaviour change first.** With `"abort"`, no destructor runs on panic,
  `catch_unwind` catches nothing, and a runtime such as Tokio can no longer turn a panicking
  task into a `JoinError`: one panic in one request ends the service. Decide on the
  semantics.
- **Code generation.** With unwinding, every call that may panic inside a function that owns
  something with a destructor needs a landing pad that runs the destructor. Measured: a
  function that builds a `Vec`, calls an opaque function and returns the length is 87
  instructions with `-C panic=unwind` (with a cleanup block that ends in `_Unwind_Resume`)
  and 77 with `-C panic=abort` (none). The landing pads are cold code, placed after the
  function's hot part, so the effect on a hot path is mostly size, not time. Measure.
- Cargo ignores `panic` for tests, benchmarks, build scripts and procedural macros; the test
  harness needs unwinding. If any crate in the graph is built with `abort`, the final binary
  must be too (rustc book).
- The rustc book for 1.100 lists a third value, `immediate-abort` (no panic hook, no message).
  Measured: rustc 1.100.0 rejects it with "requires `-Zunstable-options` and a nightly
  compiler", and Cargo offers it only behind the unstable `panic-immediate-abort` feature.

### 2.6 `overflow-checks` and `debug-assertions`

- `overflow-checks = true` makes `+`, `-`, `*` and friends panic on overflow. Off in release
  by default, where they wrap. Measured on a loop that sums a `&[u32]` with `+=`: the default
  build vectorises it (`paddd`); with `-C overflow-checks=on` it is one scalar `add` and one
  conditional jump to a panic per element, and it is not vectorised.
- That cost is why the check is off in release, and it is also why arithmetic on values that
  input can influence must use `checked_*`, `wrapping_*` or `saturating_*` explicitly
  (`.claude/rules/rust/security.md`): the profile is not a safety mechanism.
- Turning the checks on for one sensitive crate only is possible with an override
  (section 3) and keeps the hot crates unchecked.
- `debug-assertions` switches `debug_assert!` and `cfg(debug_assertions)`.

### 2.7 `incremental`

Saves intermediate state so that a small edit recompiles less. On for `dev`, off for
`release`. The rustc book: incremental compilation "inhibits certain optimizations (for
example by increasing the amount of codegen units) and is therefore not recommended for
release builds". Only workspace members and path dependencies are compiled incrementally.
Cargo turns it off by default when the `CI` environment variable is set;
`CARGO_INCREMENTAL=0` or `1` overrides everything.

### 2.8 `rpath`

Adds an output-relative run-time library search path for Rust dynamic-library dependencies
(`dylib` crates). It "is primarily useful for local development" (rustc book). A statically
linked Rust binary does not need it.

## 3. Overrides: per package and for build-time code

```toml
# Optimise dependencies in dev builds; workspace members stay at opt-level 0.
[profile.dev.package."*"]
opt-level = 2

# One named dependency (a package ID spec; "name:2.1.0" selects a version).
[profile.dev.package.image]
opt-level = 3

# A crate that parses untrusted lengths: keep overflow checks in release.
[profile.release.package.wire-format]
overflow-checks = true

# Build scripts, procedural macros and their dependencies.
[profile.release.build-override]
opt-level = 0
```

- Precedence, first match wins: the named package, then `"*"` (every non-workspace member),
  then `build-override`, then the profile, then Cargo's defaults.
- **Overrides cannot set `panic`, `lto` or `rpath`.** Those are whole-program properties.
- **Build-time code is not optimised by default** (`opt-level = 0`, 256 units, in every
  profile), because it usually runs once. A procedural macro or a build script that does
  heavy work (code generation over a large schema) is the exception: raise its
  `build-override` level and measure the total build time.
- **Generics follow the instantiating crate.** Raising `opt-level` for a dependency whose API
  is generic changes little, because the instances are compiled in your crate with your
  crate's level (Cargo book, "Overrides and generics").

## 4. Compiler flags: `RUSTFLAGS`, `[build]`, `[target]`

Some settings are not profile keys: the target CPU, target features, linker arguments,
`--emit`. Cargo passes extra flags to rustc from **exactly one** of four sources, the first
that is present:

1. the `CARGO_ENCODED_RUSTFLAGS` environment variable (flags separated by the byte 0x1f),
2. the `RUSTFLAGS` environment variable (separated by spaces),
3. all matching `[target.<triple>]` and `[target.'cfg(...)']` `rustflags` entries of the
   config files, joined,
4. `[build] rustflags`.

Consequences that cause real incidents:

- **Setting `RUSTFLAGS` in a shell or a CI step silently drops every `rustflags` entry from
  `.cargo/config.toml`**, including a `-C target-cpu` or a linker argument the project
  depends on. They are not merged.
- **`[target.*]` entries replace `[build] rustflags`** in the same way. If both exist, the
  `[build]` flags are not used for that target. (The cargo-pgo README asks for `[target]`
  for this reason.)
- **Without `--target`, the flags also apply to build scripts and procedural macros**,
  because host and target artifacts are shared. With `--target <triple>` (even the host's
  own triple) only the target's code gets them. For `-C target-cpu`, for PGO flags and for
  sanitizers, always pass `--target`.
- Config files are found from the current directory upwards, then `$CARGO_HOME/config.toml`;
  arrays from deeper files are appended after those from outer ones. A personal
  `~/.cargo/config.toml` with `rustflags` therefore changes every build on that machine: the
  release pipeline must not depend on one, or must override it.
- Cargo's own advice: do not pass through `RUSTFLAGS` what a profile key can express.

```toml
# .cargo/config.toml, in the repository
[target.x86_64-unknown-linux-gnu]
rustflags = ["-C", "target-cpu=x86-64-v3"]

[target.aarch64-unknown-linux-gnu]
rustflags = ["-C", "target-cpu=neoverse-n1"]
```

A change of these flags changes the fingerprint of every crate: expect a full rebuild.

## 5. The target CPU

### 5.1 The two flags

- `-C target-cpu=<name>` selects the instruction sets the compiler may use **and** the
  processor it tunes for. `rustc --print target-cpus` lists the names for the current
  target and marks the default: `x86-64` on `x86_64-unknown-linux-gnu`, `generic` on
  `aarch64-unknown-linux-gnu` (measured).
- `-C target-feature=+avx2,+fma,-sse4a` switches single features on or off. The rustc book
  marks the flag as unsafe: a binary that uses a feature the CPU lacks has undefined
  behaviour (in practice an illegal-instruction fault at the first such instruction, which
  may be deep inside a rarely taken path).
- Tuning without changing the instruction set (`-Z tune-cpu`) is unstable in 1.100.
- `rustc --print cfg -C target-cpu=<name>` shows what a choice enables, as `target_feature`
  lines. It is the way to check a setting without building anything.

### 5.2 The x86-64 levels

The psABI defines four levels, and rustc accepts them as CPU names. What each one enables,
measured with `rustc --print cfg -C target-cpu=<level>` (rustc 1.100.0):

| Name | `target_feature` values added to the previous level |
|---|---|
| `x86-64` (default) | `fxsr`, `sse`, `sse2` |
| `x86-64-v2` | `cmpxchg16b`, `popcnt`, `sse3`, `ssse3`, `sse4.1`, `sse4.2` |
| `x86-64-v3` | `avx`, `avx2`, `bmi1`, `bmi2`, `f16c`, `fma`, `lzcnt`, `movbe`, `xsave` |
| `x86-64-v4` | `avx512f`, `avx512bw`, `avx512cd`, `avx512dq`, `avx512vl` |

The levels leave out features that many server CPUs have, for example `aes` and `pclmulqdq`:
add those by name when the fleet has them
(`-C target-cpu=x86-64-v3 -C target-feature=+aes,+pclmulqdq`).

The default CPU of `x86_64-unknown-linux-gnu` knows only SSE2 (the Tier 1 x86-64 Windows
targets add SSE3, `cmpxchg16b` and LAHF/SAHF since Rust 1.78; check another target with
`rustc --print cfg --target <tuple>`). That is the reason a portable release binary contains no
AVX code and computes `count_ones` with shifts and masks where a single `popcnt` would do
(`simd-and-asm.md` shows the listing).

### 5.3 Why `target-cpu=native` is a deployment decision

`native` means "the CPU of the machine that runs the compiler". The binary then requires
every feature of the **build** machine.

- If the build machine is newer than any machine in the fleet, the binary faults there. The
  fault happens at the first instruction of the newer set, which may execute only on a rare
  path, hours after the deployment.
- Build machines change. A CI runner pool with mixed hardware makes the artifact depend on
  which runner took the job: the build is no longer reproducible.
- Therefore: **choose the oldest CPU the binary must run on, write it down as a named level
  or model in the repository's `.cargo/config.toml`, and enforce it at deployment.** Use
  `native` only for a benchmark on the machine that also runs it, or when build host and
  production host are the same hardware by construction.
- Check the host where the binary is installed or started, outside the binary: the CPU
  flags in `lscpu` or `/proc/cpuinfo` against the level. The binary cannot easily check
  itself: `is_x86_feature_detected!` expands to `true` for every feature that was enabled
  at compile time (its documentation says so), and the check would have to run before any
  instruction of the newer set.
- When one binary must serve several generations of hardware, keep the baseline portable and
  dispatch the few hot kernels at run time (`codegen-control.md`, `simd-and-asm.md`).
- Wider is not always faster. Whether 512-bit code helps depends on the CPU model and the
  mix of code around it; the level is a hypothesis until the latency histogram confirms it.
- On AArch64 the same reasoning applies with names such as `neoverse-n1`, `neoverse-v1`,
  `neoverse-n2` (all accepted by rustc 1.100.0). Rust 1.100 turns `-C target-feature` and
  `-C target-cpu` values that would change the ABI on Arm targets into hard errors.

## 6. A starting point, and what each line costs

```toml
[profile.production]
inherits = "release"
opt-level = 3
lto = "fat"                  # compare with "thin": section 2.3
codegen-units = 1
panic = "abort"              # only if the service's failure model allows it
debug = "line-tables-only"
split-debuginfo = "packed"   # debug information in a file next to the binary
strip = "none"
```

| Line | Buys | Costs |
|---|---|---|
| `lto`, `codegen-units = 1` | Inlining across crates and across the whole crate | Build time and memory, on every release build |
| `panic = "abort"` | No landing pads; a simpler failure model | Destructors do not run on panic; no `catch_unwind`; one panic ends the process |
| `debug = "line-tables-only"` | Usable profiles and backtraces | File size (none in the executable with `split-debuginfo = "packed"`) |
| `-C target-cpu=<fleet minimum>` | Newer instructions in every crate, including the standard library's generic code that is instantiated in your crates | The binary no longer runs on older CPUs. The precompiled parts of the standard library keep the default baseline |

Each line is a hypothesis. Add one at a time and keep it only if the benchmark and the
latency histogram of the real workload move (`measuring-and-review.md`). Record the result
next to the setting.

## Sources

- Cargo book: "Profiles" (all keys, defaults, overrides, precedence, "Overrides and
  generics"), "Configuration" (hierarchy, environment variables, `--config`,
  `build.rustflags`, `[target]`, `build.incremental`), "Build cache".
- rustc book: "Codegen options" (`codegen-units`, `debuginfo`, `force-frame-pointers`,
  `incremental`, `lto`, `opt-level`, `overflow-checks`, `panic`, `rpath`, `split-debuginfo`,
  `strip`, `target-cpu`, `target-feature`, `tune-cpu`).
- Rust release notes: 1.79 and 1.89 (frame pointers), 1.99 (the `debug` profile), 1.100 (Arm
  ABI-changing flags).
- Cargo unstable features: `panic-immediate-abort`.
- cargo-pgo README ("Caveats").
- Compiler Explorer, rustc 1.100.0: `--print cfg`, `--print target-cpus`, and the listings
  behind the "measured" statements (recorded in the kit's review log).
