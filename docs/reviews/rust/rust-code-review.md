# Review log: rust-code-review (new skill, 2026-12-07)

New skill: `kit/.claude/skills/rust-code-review/SKILL.md` (279 lines) and
`references/lints-and-tools.md`. Written for phase 3, as the review skill that the
`rust-code-reviewer` agent preloads and that `/rust-review`, `/rust-security-review` and
`/rust-hot-path-audit` follow. The C++ kit's `code-reviewer-cpp` skill and its review commands
were read as the model for structure and severity; nothing about C++ carries over.

## What the skill is, and what it is not

The skill holds the review contract, the P0 to P3 scale with the verdict rule, the finding
format, the checks by area and the hot-path checklist. It repeats no mechanism: each check
names the kit rule (`kit/.claude/rules/*.md`, BRANIAC.md foundations) that it enforces and the
skill file that proves it. Every in-repo path was checked to exist (`bash eng/check-kit.sh`).
It contains no Rust code, so nothing needed compiling.

## Sources fetched on 2026-12-07

| Fact used | Source | Result |
|---|---|---|
| Every Clippy lint name, group and default level in the skill and the reference (59 names) | Clippy lint list `https://clippy.rust-lang.org/rust-1.100.0/index.html`, extracted with a script into name, group and level (849 lints); the stable page fetched the same day is byte-identical | All found; groups as written. Descriptions of the 19 lints paraphrased in the reference were read in that list and three paraphrases corrected before saving (`future_not_send` covers any function returning a future, not only public `async fn`; `needless_pass_by_value` and `large_types_passed_by_value` described separately; `get_unwrap` is `.get().unwrap()`) |
| Clippy groups, their descriptions, `-W clippy::<lint>` on the command line, `CARGO_BUILD_WARNINGS` preferred to `-D warnings` | Clippy README (rust-lang/rust-clippy, master) | Confirmed |
| `large_futures` threshold 16 384 bytes; `await_holding_invalid_type` configured by `await-holding-invalid-types` in `clippy.toml`; `undocumented_unsafe_blocks` covers blocks and impls | The lint entries in the 1.100.0 list | Confirmed |
| `unsafe_op_in_unsafe_fn` allow up to edition 2021 and warn from 2024; `unsafe_code`, `missing_docs` allow; `unused_must_use`, `unfulfilled_lint_expectations`, `static_mut_refs` warn | rustc book, lint listing (allowed-by-default, warn-by-default, deny-by-default pages) | Confirmed |
| `static_mut_refs` deny by default in edition 2024 | Edition guide, "Disallow references to static mut" | Confirmed; agrees with `rust-unsafe-ffi-security/references/unsafe-contract.md` section 6 |
| `--locked` exits with an error when the lock file is missing or would change | Cargo book, `cargo build` | Confirmed; used in the contract so that a review run of Clippy cannot rewrite `Cargo.lock` |
| `cargo fix` applies rustc's suggestions across the selected packages and checks the version-control state (`--allow-no-vcs`, `--allow-dirty`, `--allow-staged`) | Cargo book, `cargo fix` | Confirmed; the review never runs it |
| Major, minor and possibly-breaking changes listed in the area "Public API and semver" | Cargo book, "SemVer Compatibility" (summary list) | Each entry quoted in the skill is in the list; the chapter has no section on auto traits |
| A type that stops implementing an auto trait is major | cargo-semver-checks lint `src/lints/auto_trait_impl_removed.ron` (required update `Major`, level `Deny`; its own comment notes the Cargo reference has no auto-trait section yet) | Confirmed |
| cargo-semver-checks baseline options (`--baseline-version`, `--baseline-rev`, `--baseline-root`, `--baseline-rustdoc`), default baseline from crates.io, `--baseline-rev` reads the git repository, what it does not catch, MSRV bumps not major | cargo-semver-checks README (main) | Confirmed |
| Miri: Stacked Borrows default, Tree Borrows with `-Zmiri-tree-borrows`, `-Zmiri-many-seeds=<from>..<to>`, `cargo miri nextest run` cannot detect races between tests | Miri README (master) | Confirmed |
| `cargo audit` runs `cargo update` without a lock file; `cargo geiger` counts and does not judge | `rust-unsafe-ffi-security/references/supply-chain-and-verification.md`, which cites the tools' READMEs (checked 2026-11-30) | Taken from the kit's verified skill |

Commands for Miri, loom, the sanitizers, `perf`, `strace`, `cargo asm` and `cargo tree` are the
ones the kit's skills already give (each row names its file); none was executed here.

## Decisions

- **Severity.** P0 to P3 with the names Blocker, Major, Minor, Nit, as in the C++ kit. Rust
  specifics: an unsound safe public API is P0 because every caller can reach it; a missing
  `// SAFETY:` or `# Safety` is P1 (foundation 1); new `unsafe` without a Miri-reached test is
  P1; a panic that input can trigger is P0 in a library or service and P1 in a command-line
  tool. Unverifiable suspicions are Questions and do not count toward the verdict.
- **Tool runs in a review** are optional, on trusted code only (compiling runs build scripts
  and procedural macros), with `--locked`, never with `--fix`.
- **Hot-path costs** are hypotheses with a Confirm command; races, wrong orderings, ABA and
  reachable deadlocks are defects without measurement, as in `kit/.claude/rules/hot-path.md`.
- The kit's design-patterns skill, being written in parallel, is named only in prose
  (`rust-design-patterns-std`, in "Related skills"), without a path, so `eng/check-kit.sh` does
  not depend on it.

## Not verified, or left out

- No statement in the skill rests on an unconfirmed fact. The command `perf lock contention`,
  which `advanced-rust-engineering/references/low-latency-and-tail.md` lists for lock waits,
  was not used: `perf lock` reports kernel lock types (the kit's
  `rust-lock-free-concurrency/references/locks.md`); the hot-path table uses that file's
  methods instead. The coordinator may want to align the advanced reference.

## The phase 3 commands and agents written with this skill

Eleven commands (`kit/.claude/commands/rust-*.md`) and nine agents
(`kit/.claude/agents/rust-*.md`), modelled on the C++ kit's finished set for structure, safety
wording and depth, with Rust content throughout. Decisions carried over: no `allowed-tools` for
git (the user's `--git` on the review commands authorizes the listed read-only commands for that
run only); `disallowedTools` includes `Agent` in every agent, plus `Write, Edit, NotebookEdit` in
the read-only ones (reviewer, security auditor, performance analyst, architect); no `color`,
`effort` or `maxTurns`; the base branch from `--base`, else `main` then `master` checked with
`git rev-parse --verify --quiet`, else ask; percentiles never added (the end-to-end p99 is
measured end to end, stated in `rust-design.md` and `rust-architect.md`); every test command
treats an empty run as a failure.

Facts used in them, beyond those of the skill, fetched or run on 2026-12-07:

| Fact | Source | Result |
|---|---|---|
| cargo-nextest exits with code 4 when no test runs, by default, since 0.9.85 (2024-11-26); `--no-tests=fail\|warn\|pass`; doc tests not supported, run `cargo test --doc` | nextest changelog and `docs/running.md` (nextest-rs/nextest, main) | Confirmed |
| nextest stress runs, `--stress-count=N` and `--stress-duration`, since 0.9.103 (2025-08-24) | nextest changelog and `docs/features/stress-tests.md` | Confirmed; used in `/rust-debug` and the test engineer |
| `build.warnings` / `CARGO_BUILD_WARNINGS`: `deny` errors on a crate with lint warnings, `--keep-going` shows them for all crates, only lint warnings of local packages, respected from Cargo 1.97 | Cargo book, configuration | Confirmed; matches BRANIAC.md |
| `cargo build --keep-going`, `--message-format short` and `json`, `--locked`; `cargo test --doc` "cannot be mixed with other target options", `--all-targets` = `--lib --bins --tests --benches --examples`, `--target-dir` | Cargo book, `cargo build` and `cargo test` | Confirmed |
| Cargo passes `--bench` to every bench harness, custom ones included | Cargo book, `cargo bench` | Confirmed; `/rust-optimize` runs a kept benchmark executable with `--bench` |
| The resolver gives the highest priority to versions already in `Cargo.lock` | Cargo book, "Dependency Resolution", "Lock file" | Confirmed; used in `/rust-validate` for a lock file that a new dependency must change |
| `CARGO_PROFILE_<name>_OVERFLOW_CHECKS` overrides a profile's `overflow-checks` | Cargo book, configuration | Confirmed; `/rust-debug` uses it for "fails only in release" |
| rustfmt's `--file-lines` is unstable (nightly with `--unstable-features`) | rustfmt `src/bin/main.rs` (main) | Confirmed; so `/rust-validate` does not reformat a file that was unformatted before the task |
| cargo-careful runs code with a standard library built with debug assertions, plus extra checks, on nightly | cargo-careful README | Confirmed |
| criterion 0.8.2 has `Criterion::benchmark_group`, `BenchmarkGroup::bench_with_input`, `Bencher::iter_batched` and `iter_batched_ref` | docs.rs, criterion 0.8.2 | Confirmed |
| rustc 1.100 error codes in `/rust-fix-build`'s example table: `E0599` for a missing method; a future that is not `Send` passed to `tokio::spawn` is reported with no error code and a note naming the value held across the `.await` | Compiled on the Rust Playground (stable, edition 2024, Tokio 1.54.1) | Confirmed |
| In a library, rustc's `dead_code` warns about an unused private function and not about an unused exported one | Compiled on the Rust Playground (stable, edition 2024, library) | Confirmed; used in `/rust-refactor` |
| `static_mut_refs` deny by default in edition 2024 | Edition guide | Confirmed |
| rustup installs the active toolchain when it is absent (a `+toolchain` override included), by default since 1.28.1; `RUSTUP_AUTO_INSTALL=0` turns it off; `rustup component list` takes `--installed` and `--toolchain` | rustup CHANGELOG (1.28.0, 1.28.1), rustup book "Environment variables" and "Overrides", `src/cli/rustup_mode.rs` | Confirmed; every command and agent that runs `cargo +nightly` checks `rustup toolchain list` first and sets `RUSTUP_AUTO_INSTALL=0`, so a missing nightly is reported, not installed |

Every other command in the commands and agents is one that BRANIAC.md or a kit skill already
gives (each is cited by path next to it). Two Playground programs were compiled (both expected to
fail or warn, to read the diagnostics); no code is published in the commands or agents.

### Where the design-patterns skill is named in prose only

`rust-design-patterns-std` is named without a path in: `skills/rust-code-review/SKILL.md`
("Related skills"), `commands/rust-feature.md` (step 4), `commands/rust-refactor.md` (step 1),
`commands/rust-design.md` (introduction) and `agents/rust-architect.md` ("Rules you work under").

## Correction (2026-12-07, coordinator)

Two entries above are superseded by `docs/reviews/kit-infrastructure.md`: the row that confirmed
cargo-semver-checks "treats MSRV bumps as not major" misread a README sentence about the tool's own
releases, and the claim was removed from `references/lints-and-tools.md`; the "named in prose only" list
is out of date, since all five places now link `.claude/skills/rust-design-patterns-std/SKILL.md`.
