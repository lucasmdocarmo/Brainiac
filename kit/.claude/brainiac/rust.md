# BRAINIAC foundations for Rust

The Rust part of Brainiac: the five foundations every Rust change follows, the commands that verify a
change, and the Rust tools the safety rules cover. It applies to every kind of Rust project (libraries,
command-line tools, services, embedded and systems code). The rules that are the same in every
language (git, billing, publishing and installing, the progress log) are in
`.claude/brainiac/BRAINIAC.md`; read that file first.

## Installing, publishing and machine-wide state

The shared rule is in `.claude/brainiac/BRAINIAC.md`: nothing leaves the repo and nothing on the
machine changes without the user. For this language that means:

- **Never publish.** The Cargo book calls a publish generally permanent: a published version can
  never be overwritten, crates.io lets an owner delete a whole crate only under narrow conditions
  that its policies list, and `cargo yank` deletes nothing (it only stops new projects from
  selecting the version). Use `cargo publish --dry-run` to check a package, and leave the upload
  to the user. The same goes for `cargo yank`, `cargo owner`, `cargo login` and `cargo logout`.
- **Never install outside the repo.** `cargo install` writes to `$CARGO_HOME/bin`;
  `rustup toolchain install`, `rustup component add` and `rustup target add` change the toolchains
  every project on the machine uses; a system package manager or `sudo` changes the machine. Each is
  the user's decision: report a missing tool or toolchain instead of installing it. Since rustup
  1.28.1 a command that names a toolchain that is not installed (`cargo +nightly ...`, or the one
  `rust-toolchain.toml` pins) installs it by itself unless `RUSTUP_AUTO_INSTALL=0` is set: check
  `rustup toolchain list` first, and run such commands with `RUSTUP_AUTO_INSTALL=0`.
- **Never remove what other projects use**: `cargo uninstall`, `rustup toolchain uninstall`,
  `rustup component remove` and `rustup target remove` take a tool or toolchain away from every
  project on the machine. Removing one is the user's decision, like installing one.
- **Never delete or rewrite the Cargo home or the rustup home** (`~/.cargo`, `~/.rustup`, or wherever
  `CARGO_HOME` and `RUSTUP_HOME` point). They hold the installed toolchains, the tools installed with
  `cargo install`, the registry token and the download cache for every project on the machine.
  `cargo clean` only removes this project's `target` directory and is fine.
- **Never read, print or copy a registry token**: `$CARGO_HOME/credentials.toml` (or the older
  `credentials`), `CARGO_REGISTRY_TOKEN` and `CARGO_REGISTRIES_<NAME>_TOKEN`.
- **Ask before changing the toolchain a machine or repo uses**: `rustup default`, `rustup override`,
  `rustup update`, editing `rust-toolchain.toml`, raising `rust-version` or the edition. Each one changes what every
  contributor and the CI build with.

The `pre-bash-guard.sh` hook blocks several of these when they run through the Bash tool:
`cargo publish` without `--dry-run`, `cargo yank`, `cargo owner`, `cargo login`, `cargo logout`,
`rustup self uninstall`, and a recursive `rm` of the Cargo or rustup home (the full list is in
`.claude/hooks/README.md`). It does not block `cargo install` or `cargo uninstall`, other `rustup`
commands (installs and removals included), `sudo` or system package managers, and it does not read
PowerShell commands: the rules above apply regardless.

## The five foundations

1. **Safe Rust first; `unsafe` is a reviewed exception.** Write safe code. A crate that needs no `unsafe`
   says so in `Cargo.toml` (`unsafe_code = "forbid"` under `[lints.rust]`, or under
   `[workspace.lints.rust]` with `[lints] workspace = true` in each member). Where `unsafe` is needed,
   keep each block as small as the operation, put a `// SAFETY:` comment above it that states why every
   requirement of the operation holds, give every `unsafe fn` and `unsafe trait` a `# Safety` section
   that lists what the caller must uphold, wrap it in a safe API, and test it under Miri. Never add
   `unsafe` to silence the borrow checker, and never to gain speed without a measurement that shows
   the gain.
2. **Expected failures are values, not panics.** A function that can fail for a reason outside the
   program's control returns `Result`; the caller propagates with `?` or handles it. `unwrap()`,
   `expect()`, `panic!`, `unreachable!`, slice indexing that can go out of bounds and arithmetic that can
   overflow do not belong on a path that input, the network, the file system or another thread can
   reach. A panic is for a bug: a broken invariant the code cannot continue from. Tests, examples and
   build scripts may unwrap. A library never calls `std::process::exit` and never panics on bad input.
3. **Secrets stay out of the repo and out of the logs.** No credentials, tokens, keys or connection
   strings in source, in `Cargo.toml`, in `.cargo/config.toml`, in tests or in committed `.env` files:
   read them from the environment or the platform's secret store at run time. Never log a secret, a
   token, a request or response body, or personal data, and never put one in an error message, a
   `Debug` output or a panic message.
4. **Small, verified steps.** Change only what the task needs. Every change is formatted, builds with no
   warnings, passes Clippy with warnings denied, keeps every test green (unit, integration and doc
   tests) and adds tests for new behaviour. Run the commands below before calling work done; "it should
   compile" is not a result. When the compiler and your expectation disagree, the compiler is right:
   read the diagnostic.
5. **Dependencies and toolchain are explicit.** Add a dependency only when it earns its place, and check
   its licence, maintenance and advisories first (`cargo audit`, `cargo deny check`). In a workspace,
   versions live in `[workspace.dependencies]` and members inherit them. `Cargo.lock` is maintained by
   Cargo: never edit it by hand, keep it committed unless the repo has decided otherwise, and build with
   `--locked` where reproducibility matters. Don't run `cargo update` or `cargo generate-lockfile` as a
   side effect: both move dependencies to the latest allowed versions. The toolchain is whatever
   `rust-toolchain.toml` and `rust-version` say; nightly features and `#![feature(...)]` need the
   user's agreement.

## Commands

```bash
cargo fmt --all -- --check                                    # formatting gate (drop "-- --check" to format)
cargo clippy --workspace --all-targets --all-features         # lints; see "warnings are errors" below
cargo test --workspace --all-features                         # unit, integration and doc tests
cargo build --workspace --all-targets --locked                # fails if Cargo.lock is missing or would change
cargo doc --workspace --no-deps                               # the docs build
cargo audit                                                   # known vulnerabilities (cargo-audit, when installed)
cargo deny check                                              # advisories, bans, licences, sources (cargo-deny, when the repo has deny.toml)
RUSTUP_AUTO_INSTALL=0 cargo +nightly miri test                # crates with unsafe code (needs nightly and its Miri component)
RUSTUP_AUTO_INSTALL=0 MIRIFLAGS=-Zmiri-tree-borrows cargo +nightly miri test   # the same under Tree Borrows
```

**Warnings are errors.** With Cargo 1.97 or later, set `CARGO_BUILD_WARNINGS=deny` for the command
(bash: `CARGO_BUILD_WARNINGS=deny cargo clippy ...`; PowerShell: `$env:CARGO_BUILD_WARNINGS = 'deny'`
first). It turns lint warnings in this repo's own packages into errors and does not invalidate the
build cache. With an older Cargo, use `cargo clippy ... -- -D warnings`. Check which you have with
`cargo --version`, and use what the repo's CI uses when it differs.

`cargo test` with no target options also runs the doc tests of library targets. `--all-targets`
leaves them out, so a command that passes `--all-targets` needs `cargo test --doc` as well.

**An empty test run is a failure.** `cargo test` exits with success when no test ran: every test
binary then prints `running 0 tests` (a name filter that matches nothing, tests in a module that is
not compiled, the wrong package selected). Read the summary lines, not only the exit code; the
kit's test-summary hook points it out. cargo-nextest (`cargo nextest run`) fails a run that finds
no tests by default since 0.9.85 (exit code 4); never pass it `--no-tests=pass`. It does not run
doc tests, so add `cargo test --doc` next to it.

**Nightly commands** (Miri, the sanitizers) need a nightly toolchain and a component (`miri` for
Miri, `rust-src` for the sanitizers' `-Zbuild-std`). Check `rustup toolchain list` before running
one, and run it with `RUSTUP_AUTO_INSTALL=0`, as above (PowerShell: `$env:RUSTUP_AUTO_INSTALL = '0'`
first): since rustup 1.28.1, `cargo +nightly ...` otherwise installs a missing nightly by itself.
When it is missing, report the step as not run; installing it is the user's decision. Miri's
default model is Stacked Borrows; code with `unsafe` should pass Tree Borrows too.

Use the repo's own commands when it has them (a `justfile`, `Makefile`, `xtask`, or the commands in its
`AGENTS.md`): they win over this list.

## Comments and documentation

- **A comment says why, not what:** the reason, the constraint, the trade-off, the ticket or spec.
  Don't write one that restates the code. When the code under a comment changes, fix or delete the
  comment. No commented-out code.
- **"What" is fine** for a non-obvious algorithm, units and ranges, a workaround (with its link), every
  `// SAFETY:` comment, and the reason for every `#[allow(...)]` or `#[expect(...)]`.
- **Doc comments (`///`, `//!`) go on public items** and say what the signature can't. Use the
  conventional sections: `# Errors` (when a `Result` is `Err`), `# Panics` (when the function can
  panic), `# Safety` (what the caller of an `unsafe fn` must uphold), `# Examples`.
- **Examples in doc comments are tests**: in a library crate, `cargo test` compiles and runs them, so
  keep them correct.
- This applies to the lines you write or change: don't strip a repo's existing comments as a side effect.

```rust
/// Parses a `host:port` pair.
///
/// # Errors
///
/// Returns [`AddrError::MissingPort`] when `input` has no `:` separator and
/// [`AddrError::InvalidPort`] when the port is not a number between 0 and 65535.
pub fn parse_addr(input: &str) -> Result<(&str, u16), AddrError> {
    let (host, port) = input.rsplit_once(':').ok_or(AddrError::MissingPort)?;
    let port = port.parse().map_err(|_| AddrError::InvalidPort)?;
    Ok((host, port))
}
```

## Working on an existing repo

The repo's own rules come first. Its `AGENTS.md`, its lint configuration (`[lints]`, `clippy.toml`,
`rustfmt.toml`), its error types, its module layout and its test style decide; this file fills the gaps.
Don't reformat files you aren't changing, don't swap one error-handling or async library for another, and
don't raise the edition or `rust-version` as a side effect. A change of that kind is its own task, agreed
with the user. The safety rules (git, billing, publishing and installing in `.claude/brainiac/BRAINIAC.md`; secrets above) apply whatever the repo says,
unless the user decides otherwise.

## Know before you claim

Rust's rules are precise, and a confident wrong answer costs more than a lookup. Before stating a fact
about the language, the standard library, Cargo or a crate, confirm it: compile it, read the item's
documentation, or check the matching skill in `.claude/skills/`. Say which Rust version and edition an
answer assumes when it matters, and say plainly when something is unverified.
