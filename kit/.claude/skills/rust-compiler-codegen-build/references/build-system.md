# The build: workspaces, features, build scripts, native code, speed and reproducibility

How to structure a Cargo build so that the artifact is the one that was reasoned about:
what features end up enabled, what a build script may do, how native code is compiled and
bound, how to find where build time goes, and how to make a release build repeatable.

Checked on 2026-11-27 against the Cargo book and each tool's own documentation, for Cargo
1.100.0. The two Rust files are stated per block: one was linted on the Rust Playground, one
was built and run there. Shell commands were checked against the manuals and **not executed
here**. Installing a tool, vendoring or changing a lock file is the user's decision
(`.claude/brainiac/BRAINIAC.md`).

Workspace layout, crate boundaries and dependency direction are in
`.claude/skills/advanced-rust-engineering/references/architecture-and-workspaces.md`; this
file is about the mechanics.

## 1. Workspaces

```toml
# Cargo.toml at the root: a virtual workspace (no [package] here)
[workspace]
members = ["crates/*", "xtask"]
resolver = "3"                 # required here: a virtual workspace has no edition

[workspace.package]
edition = "2024"
rust-version = "1.100"
license = "MIT OR Apache-2.0"

[workspace.dependencies]
serde = { version = "1", default-features = false }
tokio = { version = "1", features = ["rt", "net"] }

[workspace.lints.rust]
unsafe_op_in_unsafe_fn = "deny"

[profile.release]              # profiles are read from this file only
debug = "line-tables-only"
```

```toml
# crates/feed/Cargo.toml
[package]
name = "feed"
version = "0.1.0"
edition.workspace = true
rust-version.workspace = true
license.workspace = true

[dependencies]
serde = { workspace = true, features = ["derive"] }   # features add to the workspace's list
tokio.workspace = true

[lints]
workspace = true
```

Facts that decide behaviour (Cargo book):

- **One `Cargo.lock`, one `target` directory, one set of profiles** for the workspace, all at
  the root.
- **The resolver is a workspace-wide setting** read from the root. Version `"2"` (default
  for edition 2021) changed feature unification; `"3"` (default for edition 2024, Cargo 1.84
  or later) also prefers dependency versions whose `rust-version` the workspace satisfies.
  A virtual workspace without `resolver` falls back to `"1"`.
- A member can add features to an inherited dependency but cannot remove them. Since Cargo
  1.99, an edition-2024 member may set `default-features = false` on an inherited
  dependency and have it respected.
- Cargo 1.100 has lints of its own under `[lints.cargo]`, among them
  `unused_dependencies` (warn by default), which reports dependencies that no target uses.
- Since Cargo 1.91, `build.build-dir` separates intermediate artifacts from the final ones
  in `target`; Cargo 1.100 changed the internal layout of that directory and documents it
  as unstable. Scripts should take artifact paths from `cargo build --message-format=json`,
  not from guessed paths.

## 2. Features and unification

**Cargo builds each dependency once per target, with the union of the features that any
crate in the build asks for.** A feature someone else enabled is on for you too.

Consequences for a performance-sensitive build:

- **Features must be additive.** A feature that swaps an implementation (a different
  allocator, a `no-simd` switch, a "fast but unsafe" mode) will be turned on for the whole
  program by any crate that wants it. The Cargo book: enabling a feature "should not disable
  functionality".
- **The feature set depends on what is built together.** `cargo build -p server` and
  `cargo build --workspace` can compile a shared dependency with different features, so
  the binary tested by a workspace-wide CI run is not necessarily the one a package-only
  release build produces. Build the release artifact with the same package selection that
  was tested, or unify with a workspace-hack crate (below).
- **Resolver 2 and 3 do not unify** across three boundaries: target-specific dependencies
  for targets not being built; build-dependencies and procedural macros against normal
  dependencies; dev-dependencies unless a target that needs them is built. The price, in
  the Cargo book's words, is that a dependency can be built several times with different
  features: look for duplicates.
- **Default features are on unless every path to the crate turns them off.** One
  `default-features = false` does nothing if another dependency pulls the crate with
  defaults.

Seeing it:

```bash
cargo tree -e features -i tokio       # who enables which feature of tokio
cargo tree -f "{p} {f}"               # every package with its enabled features
cargo tree -d                         # packages present in more than one version
```

### `cargo-hakari` (0.9.39), in outline

A workspace-hack crate is an empty crate that depends on every shared third-party
dependency with the union of all features used anywhere in the workspace; every member
depends on it. Each dependency is then built once, with one feature set, whatever subset of
the workspace is being built. `cargo hakari init <name>` creates it, `cargo hakari generate`
fills it, `cargo hakari manage-deps` adds the dependency to the members, and
`cargo hakari verify` (or `generate --diff`) checks in CI that it is current. Its
documentation requires `Cargo.lock` to be checked in. The trade: fewer rebuilds and a single
feature set, for a generated file that must be kept up to date and features that are on in
every member.

## 3. Build scripts

A `build.rs` in the package root is compiled and run on the build machine before the
package. It talks to Cargo by printing `cargo::KEY=VALUE` lines (the `cargo::` form needs
Cargo 1.77; `cargo:` is the older spelling).

```rust
// build.rs
// Cargo.toml: [build-dependencies] cc = "1"
use std::env;

fn main() {
    // Re-run only when these inputs change. Without any `rerun-if` line Cargo re-runs the
    // script whenever any file of the package changes.
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=native/checksum.c");
    println!("cargo::rerun-if-changed=native/checksum.h");

    // The script runs on the host. Facts about the target come from Cargo's environment
    // variables, never from `cfg!` or `#[cfg]`, which describe the host here.
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").expect("Cargo sets CARGO_CFG_TARGET_ARCH");
    let target_features = env::var("CARGO_CFG_TARGET_FEATURE").unwrap_or_default();

    let mut build = cc::Build::new();
    build.file("native/checksum.c").include("native");
    // `cc` takes the optimization level, the target, debug information and position-
    // independence from Cargo's variables (OPT_LEVEL, TARGET, DEBUG): do not repeat them.
    if target_arch == "x86_64" && target_features.split(',').any(|f| f == "avx2") {
        // Only when the Rust side is compiled with AVX2 too (-C target-cpu / target-feature).
        build.flag_if_supported("-mavx2");
        println!("cargo::rustc-cfg=checksum_avx2");
    }
    // Declare the custom cfg in every run, set or not, so that `unexpected_cfgs` knows it.
    println!("cargo::rustc-check-cfg=cfg(checksum_avx2)");

    // Compiles to `libchecksum.a` in OUT_DIR and prints the `rustc-link-lib` and
    // `rustc-link-search` lines; also prints `rerun-if-env-changed` for CC, CFLAGS and the
    // other variables it reads.
    build.compile("checksum");
}
```

Linted with Clippy on the Rust Playground (cc 1.13.0 on 2026-12-07) and rustfmt-stable. It
was not run: it needs Cargo's build-script environment, a C compiler and the two source files.
The `cc` calls were checked against the cc 1.13.0 documentation.

The rules, from the Cargo book's "Build Scripts":

- **Emit at least one `rerun-if-changed` or `rerun-if-env-changed`.** Without one, Cargo
  re-runs the script when any file of the package changes. A path that names a directory is
  scanned as a whole. Change detection uses modification times.
- **Never name a file that the build does not produce.** A `rerun-if-changed` for a missing
  file makes Cargo run the script on every build (Cargo FAQ).
- **Write only into `OUT_DIR`.** Cargo does not clean it between runs, so a script must not
  assume it is empty.
- **Ask about the target through the environment** (`TARGET`, `CARGO_CFG_TARGET_ARCH`,
  `CARGO_CFG_TARGET_OS`, `CARGO_CFG_TARGET_FEATURE`, ...). `cfg!` and `#[cfg]` in a build
  script describe the machine the script runs on; the two differ in every cross build.
- **Declare every custom `cfg`** with `cargo::rustc-check-cfg` (Cargo 1.80), in every run.
- **No network, no clock, no host-specific paths.** Nothing in Cargo forbids them, which is
  the reason for the rule: a script that downloads cannot be built offline or from vendored
  sources, is not reproducible, and executes whatever the server returns with the
  developer's rights. Fetching belongs in a separate, reviewed step.
- **Keep it small.** It is compiled without optimisation by default, and a crate used both
  as a build-dependency and as a normal dependency cannot always be built just once (when
  cross-compiling, for example). `--timings` shows
  build-script runs in orange.
- `println!("cargo::warning=...")` is shown only for path dependencies unless `-vv` is used;
  `cargo::error=...` (Cargo 1.84) fails the build with a message.
- `links = "name"` in the manifest declares the native library a package binds; Cargo
  allows one package per `links` value in the graph, which prevents two copies of the same
  C library.

`RUSTFLAGS` reach build scripts unless `--target` is given (`profiles-and-flags.md`,
section 4). A build script compiled with `-C target-cpu=native` and executed on another
machine of a build farm is a real failure mode.

## 4. Native code: `cc`, `bindgen`, `cxx`

| Crate | Does | Needs on the build machine |
|---|---|---|
| `cc` 1.13.0 | Compiles C, C++ and assembly into a static archive and tells Cargo to link it | A C or C++ compiler |
| `bindgen` 0.73.2 | Generates Rust `extern` declarations and types from C (and some C++) headers | libclang; its guide requires Clang 9.0 or later |
| `cxx` 1.0.205 with `cxx-build` | Generates both sides of a typed Rust and C++ boundary from a `#[cxx::bridge]` module | A C++ compiler |

**`cc`**, from its documentation:

- It takes the target, the optimisation level and the debug setting from Cargo's variables
  (`TARGET`, `OPT_LEVEL`, `DEBUG`); position-independent code is on by default except on
  `windows-gnu` and bare-metal targets. Do not repeat them, and do not hard-code `-O3`.
- `CC`, `CXX`, `AR`, `CFLAGS`, `CXXFLAGS` are honoured, also in target-specific forms
  (`CC_aarch64_unknown_linux_gnu`, `TARGET_CFLAGS`), which is how a cross compiler is
  selected. `CROSS_COMPILE` sets a tool prefix.
- By default it prints `rerun-if-env-changed` for the variables it reads, and warnings from
  the C compiler are on (`-Wall -Wextra`).
- If `RUSTC_WRAPPER` names sccache, the C compiler is wrapped as well.
- **The C code is optimised by the C compiler with the C flags.** `-C target-cpu` on the
  Rust side does not reach it; mirror the decision through `CFLAGS` or `.flag_if_supported`,
  as the example does. Calls between the two languages are not inlined unless the build
  uses cross-language LTO (`lto-pgo-bolt.md`).

**`bindgen`**: the guide's pattern is a `wrapper.h` that includes the headers, and in
`build.rs` a `bindgen::Builder::default()` with `.header("wrapper.h")`,
`.parse_callbacks(Box::new(bindgen::CargoCallbacks::new()))` and `.generate()`, followed by
`write_to_file` into `OUT_DIR`; `CargoCallbacks` prints `rerun-if-changed` for
the wrapper and every header it includes. `allowlist_function`, `allowlist_type` and the
`blocklist_*` methods limit what is generated. The alternative is to run the `bindgen`
command (`bindgen-cli`) once and commit the output, which removes libclang from every build
and every CI machine at the cost of regenerating by hand; for a stable C API that is often
the better trade. Not compiled here: bindgen is not on the Playground.

**`cxx`**: `cxx_build::bridge("src/main.rs")` returns a `cc::Build`, to which the C++ files
and the standard are added (`.file("src/engine.cc").std("c++20").compile("engine")`). Its
documentation states that the bridge works at "zero or negligible overhead", without
copying or serialisation; the supported types are a fixed set (`cxx.rs` lists them). Not
compiled here.

Safety and review of the boundary itself belong to the kit's rules
(`.claude/rules/rust/security.md`, "`unsafe` and FFI").

## 5. `xtask`: project automation in Rust

The pattern (it is a convention, not a tool; its README says it is "not an officially
recommended workflow" and notes that Cargo itself uses it): a workspace member named
`xtask` holds a small binary, and an alias makes `cargo xtask <task>` run it.

```toml
# .cargo/config.toml
[alias]
xtask = "run --package xtask --"
```

```rust
// xtask/src/main.rs: run as `cargo xtask <task>` through the alias in .cargo/config.toml.
use std::env;
use std::process::{Command, ExitCode};

fn cargo(args: &[&str]) -> Result<(), String> {
    // Cargo sets CARGO to its own path for the programs it runs: use the same Cargo.
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(&cargo)
        .args(args)
        .status()
        .map_err(|error| format!("cannot run cargo: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`cargo {}` failed with {status}", args.join(" ")))
    }
}

fn run(task: &str) -> Result<(), String> {
    match task {
        // What the pipeline runs, in the same order, so that a local run means the same.
        "ci" => {
            cargo(&["fmt", "--all", "--check"])?;
            cargo(&[
                "clippy",
                "--workspace",
                "--all-targets",
                "--locked",
                "--",
                "-D",
                "warnings",
            ])?;
            cargo(&["test", "--workspace", "--locked"])
        }
        // The release artefact: one place that knows the profile and the target.
        "dist" => cargo(&[
            "build",
            "--locked",
            "--profile",
            "production",
            "--target",
            "x86_64-unknown-linux-gnu",
        ]),
        other => Err(format!("unknown task `{other}`; tasks: ci, dist")),
    }
}

fn main() -> ExitCode {
    let Some(task) = env::args().nth(1) else {
        eprintln!("usage: cargo xtask <ci|dist>");
        return ExitCode::from(2);
    };
    match run(&task) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("xtask: {message}");
            ExitCode::FAILURE
        }
    }
}
```

Built on the Rust Playground, rustfmt-stable and clean under Clippy; run there without
arguments it prints the usage line and exits with status 2, as written. The `cargo` calls
inside were not executed.

Why it suits a performance-sensitive repository: the exact release command (profile, target,
`--locked`, the PGO sequence of `lto-pgo-bolt.md`) is code in the repository, the same on
every developer machine and in CI, with no shell dialect in between. Keep its dependencies
few: it is compiled before anything it runs.

## 6. Where build time goes

Measure before changing anything:

```bash
cargo build --release --timings       # HTML report: target/cargo-timings/cargo-timing.html
cargo llvm-lines --release            # which generic functions generate the most IR
cargo tree -d                         # duplicate versions: each one is compiled
```

The timings report shows each compilation unit over time, which units wait for which, the
code-generation part of each, and build-script runs. Read it for: one crate that everything
waits for; a long tail where only one unit runs (the final crate and the link); procedural
macros early on the critical path.

Levers, each with its cost:

| Lever | Effect | Cost |
|---|---|---|
| Split a large crate along a real boundary | Units compile in parallel; an edit rebuilds less | Generic code is still instantiated in its users; cross-crate inlining now depends on `#[inline]` or LTO |
| Non-generic inner functions; fewer distinct instantiations | Less IR to optimise | None at run time when done as in `codegen-control.md` |
| Turn off unused features of dependencies | Less code compiled | Check unification (section 2) |
| Remove unused dependencies | Whole crates disappear | `[lints.cargo] unused_dependencies` (Cargo 1.100). `cargo-udeps` (0.1.61) needs a nightly toolchain to run; `cargo-machete` (0.10.1) describes itself as fast "yet imprecise" and documents its false positives |
| `[profile.dev.package."*"] opt-level` | Faster dependencies in dev runs | Longer first build |
| A faster linker | Shorter link step, which every edit pays | `binary-size-and-linking.md`, section 5 |
| `debug = "line-tables-only"` in dev | Less debug information to generate and link | Weaker debugging |
| Thin instead of fat LTO; a separate profile for everyday release builds | Shorter release builds | A different artifact from the one that ships: benchmark the shipping profile |
| `sccache` | Reuses compiled crates across checkouts and CI machines | Below |

### `sccache` (0.21.0)

A compiler cache used as a wrapper: `build.rustc-wrapper = "sccache"` in Cargo's config, or
`RUSTC_WRAPPER=sccache`. `sccache --show-stats` prints hits and misses. From its
documentation on Rust:

- **Crates that invoke the system linker are not cached**: `bin`, `dylib`, `cdylib` and
  `proc-macro` crates. The gain is in library crates, which is most of a dependency graph.
- **Incrementally compiled crates are not cached by default**, and sccache refuses to run
  with `CARGO_INCREMENTAL=1` unless told otherwise. For a dev build that means workspace
  members are not cached; CI, where Cargo turns incremental compilation off, benefits most.
- **Absolute paths must match for a hit** unless `SCCACHE_BASEDIRS` strips a prefix.
- The cache key includes the compiler, its arguments and the environment it reads; a
  procedural macro that reads files or environment variables behind rustc's back may be
  cached incorrectly (listed as a known caveat).

A cache is part of the supply chain of the artifact. For the binary that ships, decide
whether cached objects are acceptable, and who can write to the cache.

### `cargo-nextest` (0.9.152), in outline

A test runner: it builds the test binaries with Cargo, lists the tests, and runs **each test
in its own process**, in parallel across binaries, with per-test timing, retries, timeouts
and JUnit output. `cargo nextest run`; `-P <name>` selects a nextest profile from
`.config/nextest.toml`, `--cargo-profile <name>` the Cargo profile; `--partition` splits a
run across CI machines; `cargo nextest archive` packages built tests to run elsewhere
(useful after a cross build). **It does not run doctests**: its documentation says to run
`cargo test --doc` separately, which is what `.claude/rules/rust/testing.md` requires. Process
isolation changes behaviour for tests that share process-wide state.

## 7. Reproducible release builds

A release build is reproducible when the same commit gives the same binary on another
machine. What Cargo and rustc give you, and what remains open:

| Input | Control |
|---|---|
| Dependency versions | `Cargo.lock` committed; `cargo build --locked` fails if the lock file is missing or would change. `--frozen` is `--locked` plus `--offline`. The Cargo FAQ: `cargo new` tracks `Cargo.lock` by default, and deterministic builds are the reason |
| Dependency sources | `cargo vendor` copies all crates.io and git dependencies into a directory and prints the `[source]` configuration that makes Cargo use it. The copy is read-only for Cargo; change a dependency through `[patch]` |
| Toolchain | `rust-toolchain.toml` with an exact version (`channel = "1.100.0"`), not `stable` |
| Flags | In the repository's `.cargo/config.toml` and profiles; no reliance on `RUSTFLAGS` from a developer's shell or on `~/.cargo/config.toml` (`profiles-and-flags.md`, section 4) |
| Target CPU | A named level or model, never `native` |
| Paths embedded in the binary | `--remap-path-prefix FROM=TO` (rustc; debug information, panic messages, `file!()`); `--remap-path-scope` (stable since Rust 1.95) limits what is remapped. Cargo's profile key `trim-paths` is still unstable in 1.100 |
| Build scripts and procedural macros | No network, no timestamps, no host paths (section 3); these are the inputs the tools above do not control |
| Profiles for PGO | Stored with the commit they were recorded from (`lto-pgo-bolt.md`) |
| Native code | The C compiler and its flags are inputs too: pin them, for example with a container image |

```bash
cargo build --locked --profile production --target x86_64-unknown-linux-gnu \
    --config 'build.rustflags=["--remap-path-prefix", "/build/src=."]'
```

Check this command before use: `[target.x86_64-unknown-linux-gnu] rustflags` in a config
file takes precedence over `build.rustflags` (section 4 of `profiles-and-flags.md`), so in
a project that sets target flags the remapping has to be added there.

The rustc book's caveats for path remapping: the linker can embed paths on its own (the
`.pdb` on Windows MSVC; `OSO` entries on Apple platforms need the linker's `-oso_prefix`),
and the remapping is textual.

Verification is a comparison: build twice, in two different directories or machines, and
compare the hashes of the binaries. A difference is found with a binary diff of the two
files. None of the Cargo and rustc documents read for this file promises bit-for-bit
reproducibility in general; what a given project achieves is established by that test.

## Sources

- Cargo book: "Workspaces", "Features", "Dependency resolution" (resolver versions),
  "Specifying dependencies" (workspace inheritance), "Build scripts", "Build script
  examples", "Environment variables", "Configuration" (`build.rustc-wrapper`,
  `build.build-dir`, `[alias]`), "Reporting build timings", "Build cache", "Lints"
  (`[lints.cargo]`), "FAQ"; manual pages `cargo build`, `cargo tree`, `cargo vendor`;
  unstable features (`trim-paths`).
- rustc book: "Remap source paths"; "Command-line arguments".
- Rust release notes: 1.77, 1.80, 1.84, 1.91, 1.95, 1.99, 1.100 (Cargo sections).
- docs.rs: cc 1.13.0 (crate page and `Build`), cargo-hakari 0.9.39 (crate page and "about").
- The bindgen User Guide; `cxx.rs` (overview and "Cargo-based setup").
- READMEs: `matklad/cargo-xtask`, `mozilla/sccache` (and `docs/Rust.md`),
  `est31/cargo-udeps`, `bnjbvr/cargo-machete`; `nexte.st` (home, "How nextest works",
  running tests, configuration).
- crates.io for versions.
