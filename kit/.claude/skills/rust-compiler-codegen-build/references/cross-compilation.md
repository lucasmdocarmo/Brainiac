# Cross compilation

Building on one machine for another: what a target is and how far it is supported, the three
things a cross build needs, the tools that provide them (`cross`, `cargo-zigbuild`,
`cargo-dinghy`), and how to run and trust the result.

Checked on 2026-11-27 against the rustc book ("Platform support", "Target tier policy"), the
rustup book, the Cargo book ("Configuration"), the Reference, the QEMU user-mode
documentation and the README of each tool, for Rust 1.100.0. **No command here was
executed**: this machine has no toolchain. Installing targets, containers or Zig is the
user's step.

## 1. Targets and tiers

A target is named by a tuple such as `aarch64-unknown-linux-gnu`
(architecture, vendor, operating system, environment). `rustc --print target-list` lists
them; `rustc --print cfg --target <tuple>` shows what code can test with `#[cfg]`.

The tiers (rustc book):

- **Tier 1: "guaranteed to work".** Official binaries, and the test suite runs on every
  change.
- **Tier 2: "guaranteed to build".** Official builds of the standard library; tests are not
  always run. The page says the level of quality control "is likely to be lower".
- **Tier 3**: the code exists; nothing is built or tested automatically, and official
  builds are not available.
- "With host tools" means rustc and Cargo themselves run there.

Tier 1 with host tools in Rust 1.100: `aarch64-apple-darwin`, `aarch64-pc-windows-msvc`
(since 1.91), `aarch64-unknown-linux-gnu`, `i686-unknown-linux-gnu`,
`x86_64-pc-windows-gnu`, `x86_64-pc-windows-msvc`, `x86_64-unknown-linux-gnu`.
Tier 2 with host tools includes `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`
(both with musl 1.2.5) and, since Rust 1.90, `x86_64-apple-darwin`.

The page also gives each target's floor: `x86_64-unknown-linux-gnu` and
`aarch64-unknown-linux-gnu` need glibc 2.17 or later, with kernel 3.2 and 4.1 respectively.

For a latency-critical deployment the tier is a risk statement: a Tier 2 target's standard
library is built for you but its tests may never have run on the commit you use.

## 2. What a cross build needs

1. **The standard library for the target.** `rustup target add aarch64-unknown-linux-gnu`
   installs the precompiled `rust-std` (Tier 1 and 2). The rustup book is explicit that this
   is all it installs.
2. **A linker for the target**, and the target's C library to link against. rustc calls a C
   compiler driver as the linker on Unix-like targets; for another architecture that is a
   cross toolchain (`aarch64-linux-gnu-gcc`), Clang with a sysroot, or Zig.
3. **A C compiler for the target**, when any dependency compiles C or C++ in a build script.

```toml
# .cargo/config.toml
[target.aarch64-unknown-linux-gnu]
linker = "aarch64-linux-gnu-gcc"
rustflags = ["-C", "target-cpu=neoverse-n1"]
```

- `linker` becomes `-C linker`. The environment form is
  `CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER`.
- The `cc` crate picks the C compiler from `CC_aarch64_unknown_linux_gnu` (or
  `CC_aarch64-unknown-linux-gnu`, `TARGET_CC`, `CC`), and falls back to a name with the
  usual prefix; `CROSS_COMPILE` sets the prefix (`build-system.md`, section 4).
- `cargo build --target aarch64-unknown-linux-gnu` puts the output in
  `target/aarch64-unknown-linux-gnu/<profile>/`.
- **`--target` changes what `RUSTFLAGS` apply to**: with it, build scripts and procedural
  macros are compiled for the host without those flags (`profiles-and-flags.md`).
- **Build scripts run on the host.** A script that uses `cfg!(target_arch = ...)` to decide
  something about the target decides it about the build machine
  (`build-system.md`, section 3). This is the most common way a cross build produces a
  wrong artifact without failing.
- **The binary links against the cross toolchain's glibc**, and may require that version or
  newer at run time. Check the highest `GLIBC_x.y` symbol version it needs
  (`objdump -T app | grep GLIBC`) against the oldest machine it must run on.

## 3. Tools that supply the toolchain

### `cross`

A wrapper with Cargo's command line that runs the build inside a container image holding
the cross toolchain, the target's libraries and QEMU. It needs Docker (20.10 or later) or
Podman (3.4.0 or later) and rustup.

```bash
cross build --release --target aarch64-unknown-linux-gnu
cross test --target aarch64-unknown-linux-gnu
```

- Configuration: a `Cross.toml` at the project root or `[workspace.metadata.cross]` in
  `Cargo.toml`: a custom `image`, `pre-build` commands that install target libraries,
  environment passthrough.
- `cross test` runs the tests under QEMU user-mode emulation. Its README warns that tests
  can fail because of QEMU and that QEMU has trouble with programs that spawn threads.
- **Version state**: the newest release on crates.io is 0.2.5, from February 2023; the
  repository is active and its README installs from git
  (`cargo install cross --git https://github.com/cross-rs/cross`). A pipeline that uses it
  should pin a commit and an image digest.
- The glibc of the image is the glibc the binary is linked against; the README documents
  images based on an older distribution for wider compatibility.

### `cargo-zigbuild` (0.24.1)

Uses Zig's bundled Clang, linker and C libraries as the linker and C compiler, with no
container. Zig is installed separately (current stable: 0.17.1, 2026-11-02), and the Rust
target still comes from `rustup target add`.

```bash
cargo zigbuild --release --target aarch64-unknown-linux-gnu
cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.17    # link against glibc 2.17
cargo zigbuild --release --target x86_64-unknown-linux-musl
```

**Targeting a glibc version** is its distinctive feature: the suffix selects the symbol
versions the binary may use, so a build on a current distribution runs on an old one. From
the README's own list of caveats:

- **Without `--target`, Zig is not used at all**: the command is a plain `cargo build`.
- An invalid glibc version falls back to a default without the warning being shown.
- The version targeting "does not necessarily match the behaviour of dynamically linking to
  a specific version of glibc on the build host" (it gives 2.32 against a 2.31 host as a
  case that runs when it should not).
- `-C linker` in `RUSTFLAGS` opts out of Zig. `-C target-feature=+crt-static` with glibc is
  not supported: use a `*-musl` target for a static binary.
- `zig cc` is run with `-nostdinc` and without the system search paths, so headers and
  libraries installed on the host are not found unless added (`CFLAGS='-isystem ...'`,
  `RUSTFLAGS='-L ...'`).
- Without the suffix, the glibc version depends on the Zig release.

The C code of dependencies is then compiled by Zig's Clang, not by the system compiler: a
different compiler version from the one a native build uses, which matters for anything
performance-sensitive in C. Zig is pre-1.0; pin its version.

### `cargo-dinghy` (0.8.6), in outline

A Cargo extension for building, testing and benchmarking **on a device**: Android and iOS
phones, and boards reachable over SSH. `cargo dinghy -d <device> test` cross-compiles,
copies the test binaries and their resource files to the device and runs them there. Its
README describes the set-up per platform. It is the tool when the question is how the code
behaves on the real target hardware.

## 4. Running the result on the build machine

Cargo runs a foreign binary through a runner, for `cargo run`, `cargo test` and
`cargo bench`:

```toml
# .cargo/config.toml
[target.aarch64-unknown-linux-gnu]
linker = "aarch64-linux-gnu-gcc"
runner = ["qemu-aarch64", "-L", "/usr/aarch64-linux-gnu"]
```

- `runner` is a program with arguments (a string or an array); Cargo appends the path of
  the executable and its arguments. The environment form is
  `CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER`.
- `qemu-aarch64` is QEMU's user-mode emulator: it runs a Linux program of another
  architecture by translating its instructions and forwarding its system calls to the host
  kernel. `-L <path>` sets the prefix under which the target's dynamic loader and libraries
  are found; `-cpu <model>` selects the emulated CPU. The path above is where Debian-family
  cross packages put the AArch64 libraries; it differs by distribution.
- A static binary (musl) needs no `-L`.

What emulation is good for, and what not:

- **Good for correctness**: the test suite on another architecture, another word size or
  another byte order.
- **Worthless for timing.** Translated code has nothing in common with the target's
  performance: no benchmark, no latency measurement and no conclusion about SIMD or atomics
  cost comes from QEMU. Measure on the hardware (`cargo-dinghy`, or copy the benchmark
  binary).
- **Not a model of the hardware's memory ordering.** Passing concurrent tests under
  emulation on an x86-64 host says little about a weakly ordered CPU
  (`.claude/skills/rust-lock-free-concurrency/references/verification.md`).
- **CPU features**: the emulated CPU may lack or have features the real one differs in;
  run-time detection sees the emulated set.

Two cheaper checks that need no emulator:

- `cargo check --target <tuple>` type-checks for the target and needs only the installed
  standard library, no linker. It catches `cfg` mistakes and code that does not compile
  there.
- Miri interprets for a foreign target: `cargo +nightly miri test --target
  s390x-unknown-linux-gnu` runs the tests as a big-endian program (Miri README), which is
  the quickest way to find byte-order assumptions. It needs the nightly toolchain with the
  `miri` component, which the user installs; check `rustup toolchain list` first and run the
  command with `RUSTUP_AUTO_INSTALL=0`, because since rustup 1.28.1 `cargo +nightly` otherwise
  installs a missing toolchain by itself.

And to see the code the target would run, Compiler Explorer or
`cargo asm --target <tuple>` (`pipeline-and-reading-output.md`).

## 5. A checklist for a cross-built artifact

- The target tuple, the target CPU and the glibc (or musl) version are written in the
  repository, not in a developer's environment.
- `cargo tree --target <tuple>` was read: target-specific dependencies differ.
- No build script decides anything from the host's `cfg`.
- C dependencies were compiled by a pinned compiler with flags that match the Rust side's
  target CPU.
- The binary's required glibc version was checked against the oldest host.
- The tests ran on the target architecture (emulated or real), and the benchmarks ran on
  real hardware of the production model.
- The artifact that was tested is the artifact that ships.

## Sources

- rustc book: "Platform support" (tiers, tables, floors), "Target tier policy"; release
  notes 1.90, 1.91, 1.93.
- rustup book: "Cross-compilation".
- Cargo book: "Configuration" (`[target]`: `linker`, `runner`, `rustflags`; environment
  variables), "Build cache" (output directories), "Build scripts" (host against target).
- docs.rs: cc 1.13.0 (environment variables).
- READMEs: `cross-rs/cross`, `rust-cross/cargo-zigbuild`, `sonos/dinghy`; crates.io and the
  GitHub API for versions and dates; `ziglang.org/download/index.json` for the Zig version.
- QEMU documentation, "QEMU User space emulator" (`-L`, `-cpu`).
- Miri README ("Cross-interpretation").
