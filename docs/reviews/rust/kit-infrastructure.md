# Review log: kit infrastructure (everything that is not a skill)

## Final revision (2026-12-07)

Second, independent pass over the files of the kit that are not skills, read start to end:
`kit/.claude/braniac/BRANIAC.md`, the ten rules, `kit/.claude/hooks/README.md`, the decision
records, `kit/.claude/fixes/`, the eleven commands and nine agents, the `rust-code-review` skill
(written today with the commands and agents), the three templates, the Copilot and Cursor pointer
files, and the root documents `README.md`, `AGENTS.md`, `CHANGELOG.md` (new 0.3.0 entry),
`docs/roadmap.md`, `THIRD-PARTY-NOTICES.md`, `braniac-rust.json` and `plugin.json`. The hook scripts
and the other skills were read to check what these files say about them, and not edited. The C++
kit's review of the same files (`braniac-cpp/docs/reviews/kit-infrastructure.md`) was read first,
and every class of problem it found was looked for here.

### Changes

| File | Was | Now | Source |
|---|---|---|---|
| `BRANIAC.md`, publishing | "`cargo publish` is permanent: ... its code cannot be deleted" | the Cargo book's "generally permanent": a version can never be overwritten, crates.io lets an owner delete a whole crate only under narrow conditions its policies list, `cargo yank` deletes nothing | Cargo book, "Publishing on crates.io" ("a publish is generally permanent"); RFC 3660; crates.io development update, blog.rust-lang.org 2025-02-05 ("Crate deletions") |
| `BRANIAC.md`, new bullet | No rule on installing: nothing said that `cargo install` writes to `$CARGO_HOME/bin` or that rustup installs toolchains by itself | "Never install outside the repo": `cargo install`, `rustup toolchain install`, `rustup component add`, `rustup target add`, system packages and `sudo` are the user's decision; since rustup 1.28.1 a missing toolchain named by `+toolchain` or `rust-toolchain.toml` is installed unless `RUSTUP_AUTO_INSTALL=0`; check `rustup toolchain list` first. Section renamed "Publishing, installing and machine-wide state" | rustup book, "Environment variables" (`RUSTUP_AUTO_INSTALL`, default 1, "installs the active toolchain when it is absent"); rustup `CHANGELOG.md` 1.28.1; FACTS-RUST.md |
| `BRANIAC.md`, toolchain bullet | `rustup default`, `rustup override`, `rust-toolchain.toml`, `rust-version`, edition | adds `rustup update`, which replaces the installed toolchains every project uses | rustup book, `basics.html` (`rustup update` downloads the new release of the installed channels, and may also update rustup itself) |
| `hooks/README.md`, guard table | "Toolchain removal ... Allowed: `rustup update`, `rustup show`, `rustup component add`" (read as endorsed) | `rustup show`, `rustup toolchain list`; `rustup update` and `rustup component add` listed as allowed by the guard but installing, which the paragraph below says is the user's decision | `check_rustup` (only `self uninstall` is blocked); `BRANIAC.md` |
| `BRANIAC.md`, guard sentence | "The `pre-bash-guard.sh` hook blocks the commands above that cannot be undone" | names what it blocks, points to the hook README, and says it does not block `cargo install`, other `rustup` commands, `sudo` or package managers, and does not read PowerShell commands | `pre-bash-guard.sh` read in full; probed: `cargo install cargo-nextest`, `rustup toolchain uninstall nightly`, `rustup default nightly`, `cargo uninstall foo` exit 0; `cargo publish`, `sudo cargo publish`, `rm -rf $HOME/.cargo` exit 2 |
| `BRANIAC.md`, "Commands" | `cargo +nightly miri test` only | `RUSTUP_AUTO_INSTALL=0` on both nightly lines, and the Tree Borrows run (`MIRIFLAGS=-Zmiri-tree-borrows`) | Miri README (`-Zmiri-tree-borrows`); rustup book; `rust-unsafe-ffi-security/SKILL.md`, "Aliasing and pointers" |
| `BRANIAC.md`, "Commands" | Nothing on an empty test run | "An empty test run is a failure": `cargo test` exits with success when every binary prints `running 0 tests`; read the summary; cargo-nextest fails such a run by default since 0.9.85 (exit code 4), never `--no-tests=pass`, and needs `cargo test --doc` | nextest changelog 0.9.85 ("exit with code 4 (`NO_TESTS_RUN`)"); Miri README ("`cargo-nextest` does not support doctests") |
| `BRANIAC.md`, "Commands" | Nothing on nightly toolchains | "Nightly commands": a component (`miri`, or `rust-src` for `-Zbuild-std`), check `rustup toolchain list`, `RUSTUP_AUTO_INSTALL=0`, report the step as not run when missing; code with `unsafe` should pass Tree Borrows too | rustup book; Unstable Book, sanitizers (`-Zbuild-std`); Miri README (installation names only the `miri` component) |
| `BRANIAC.md`, doc tests | "`cargo test` with no target options also runs the doc tests"; "Examples in doc comments are tests: `cargo test` compiles and runs them" | "the doc tests of library targets"; "in a library crate" | Cargo book, `cargo test`, "Target Selection" ("doc tests for the lib target") |
| `rules/00-braniac.md` | "no installing into system directories" | no installing outside the repo (`cargo install`, rustup toolchains, components and targets, system packages); the section name as renamed | `BRANIAC.md` above |
| `rules/hot-path.md` | five skills named without their path | `.claude/skills/<name>/SKILL.md` paths, and the hot-path checklist of `rust-code-review` added next to the one in `low-latency-and-tail.md` | REVISE-RUST.md item 6; `eng/check-kit.sh` |
| `rules/hot-path.md` | "Rust reorders the fields of a default-`repr` struct" | the default representation guarantees no field order (the compiler may reorder to save padding) | Rust Reference, "Type layout", "The Rust representation" (no guarantees of data layout) |
| `rules/hot-path.md`, pre-allocation | "`with_capacity` for the peak" with no word on maps | a `HashMap` whose keys come and go can reallocate below its capacity: size it above the peak and prove it with the allocation test | FACTS-RUST.md (hashbrown 0.17.1: reserve 2n under churn); `rust-design-patterns-std/references/collections.md` (measured: `with_capacity(1000)` 1 allocation, `with_capacity(2000)` 0) |
| `rules/hot-path.md`, async bullet | "Bound every queue and channel" | adds that a bound does not stop allocation: Tokio's bounded `mpsc` allocates blocks as it fills | FACTS-RUST.md (127 allocations filling 4 096 slots, tokio 1.54.1); `rust-data-messaging/references/off-the-hot-thread.md` |
| `rules/testing.md` | No rule that an empty run fails; `cargo +nightly miri test` under its default model, with no toolchain check | DO count an empty run as a failure (never `--no-tests=pass`); Miri under Stacked Borrows and again with `-Zmiri-tree-borrows`, as `RUSTUP_AUTO_INSTALL=0 cargo +nightly miri test` after checking `rustup toolchain list`, a missing nightly reported, not installed (the same wording as `BRANIAC.md`, "Commands") | as for `BRANIAC.md`; rustup `CHANGELOG.md` 1.28.1 |
| `rules/security.md` | "`std::process::Command` passes each argument to the program directly, without a shell" with no caveat | adds the `Command` documentation's warning: on Windows `cmd.exe` and `.bat` files decode arguments in a non-standard way, so untrusted input passed to them can run commands | std `Command::arg` and `Command::args`, "On Windows, use caution with untrusted inputs" |
| `rules/security.md` | "Run `cargo audit`" | only where `Cargo.lock` exists: without one it runs `cargo update --workspace` to create it, which the same rule forbids as a side effect | cargo-audit `src/lockfile.rs` (`generate()` runs `cargo update --workspace`) and README ("Only run it on projects you trust") |
| `hooks/README.md`, git paragraph | "Both match command text ... `/usr/bin/git`, `bash -c 'git ...'` or a git command typed in PowerShell is not judged by the guard" | the ask rules match text and miss `/usr/bin/git ...` and `bash -c 'git ...'`; the guard reads command words and does judge both, but reads only the Bash tool; installing is not blocked | Claude Code permissions page, "What a Bash rule doesn't match" and "Wrappers"; probed: `/usr/bin/git push --force origin main` and `bash -c 'git push --force'` exit 2 |
| `hooks/README.md`, script table | file protection: `.env`, keys, `Cargo.lock`, `credentials.toml`, `.git` | adds `.env.*`, the key extensions, `package-lock.json`, `yarn.lock`, `pnpm-lock.yaml` and the older `credentials`, as the script does | `protect-sensitive-files.sh`; probed, exit 2 for each, exit 0 for `src/main.rs` and `Cargo.toml` |
| `hooks/README.md`, guard table | shared cache `~/.cargo`, `~/.rustup`, `$CARGO_HOME`, `$RUSTUP_HOME`; publish allowed with `--dry-run` | adds `$HOME/...` and "anything under them"; `-n` | `is_shared_cache`, `check_cargo`; probed: `rm -r $HOME/.rustup/toolchains`, `rm -r ~/.cargo/registry` exit 2, `cargo publish -n` exit 0 |
| `hooks/README.md`, parser paragraph | wrappers `sudo/env/command/nohup`; follows `bash -c`, `$(...)`, `xargs`, `find -exec` | adds `doas`, `exec`, the other shells, backticks, `timeout`, and the JSON-escape decoding without `jq` | `check_segment`, `check_wrapper`, lines 34 to 44 of `pre-bash-guard.sh`; probed: `doas cargo publish`, `exec git push -f`, `zsh -c 'cargo yank ...'`, a backtick `git reset --hard`, `timeout 10 git clean -fd`, `busybox sh -c "rm -rf src"` exit 2; a heredoc body mentioning a force push exit 0, a force push on the line after it exit 2 (stdin JSON, no `jq`) |
| `knowledge/decisions/007-command-word-guard.md` | referred to ADR-006, which this kit does not have; `.github/scripts/test-hooks.sh` on windows-latest with shellcheck; "~7s", "~250ms", "~15ms"; "faster ... with no subprocesses"; wrapper list without `doas`; `cargo login` only; "Rust repos routinely carry front-end tooling" | ADR-006 sentence removed; `eng/test-hooks.sh` in the kit repo, run by the maintainer; the upstream's 7 s attributed to it and this kit's own measurement with its method (below); one bash process, `sed` when `jq` is absent; `doas`, the other shells; `cargo logout`; the stricter rules listed; "some Rust repos"; what a form the guard does not parse does | the kit repo has no `.github/` and no ADR-006; measurement below; `pre-bash-guard.sh` |
| `commands/rust-validate.md`, step 3 | "If Cargo reports that a package has no library target for `--doc`, name the library crates with `-p`" | Cargo stops with "no library targets found" only when none of the selected packages has one; then there are no doc tests and the step is not applicable | Cargo `src/ops/cargo_compile/unit_generator.rs` (the error is raised only when `libs.is_empty()` over all selected packages) |
| `commands/rust-validate.md`, step 7 | "Nightly only, on the Linux targets the Unstable Book lists" | on a target the Unstable Book lists for that sanitizer (AddressSanitizer also has Apple, FreeBSD and Fuchsia targets); the commands use x86-64 Linux | `rust-debugging-profiling-observability/references/ub-detection.md`, section 3 (from the Unstable Book) |
| `commands/rust-review.md`, `commands/rust-refactor.md`, `rust-code-review/references/lints-and-tools.md` | cargo-semver-checks' default baseline "the latest version on crates.io" | the crate's latest release on crates.io that is not yanked, not a pre-release and not newer than the version in `Cargo.toml` | cargo-semver-checks `src/rustdoc_gen.rs`, `choose_baseline_version`; README ("the previous version of the crate") |
| `rust-code-review/references/lints-and-tools.md` | "It treats ... MSRV bumps as not major" | removed: that README sentence ("MSRV bumps are not considered major changes") is the tool's policy for its own releases, under "What is the MSRV policy with respect to semver?" next to "find the MSRV of the cargo-semver-checks version you are using"; a raised `rust-version` is "possibly breaking" in the Cargo SemVer chapter, to judge by hand | cargo-semver-checks README; Cargo book, SemVer ("Possibly-breaking: changing the minimum version of Rust required") |
| `rust-code-review/SKILL.md`, area 5 | `references/tokio-runtime.md`, `references/async-internals.md` (relative paths that read as this skill's own folder) | full `.claude/skills/rust-async-io-networking/references/...` paths | wording; the files exist |
| `commands/rust-refactor.md` | a non-generic function moved to another crate is "no longer inlined across crates without `#[inline]` or LTO" | a real call unless it is small, marked `#[inline]`, or the build uses LTO, with the pointer to the compiler skill (the same wording as `/rust-hot-path-audit`) | FACTS-RUST.md (small non-generic functions inlinable across crates since 1.75); `rust-compiler-codegen-build/SKILL.md`, "What the compiler and the build cost on a hot path" |
| `commands/rust-debug.md`, core-file row | "A panic leaves a core only with `panic = "abort"`" | an ordinary panic, yes (with `unwind` a main-thread panic exits with status 101); a panic that cannot unwind (out of an `extern "C"` function since Rust 1.81, or inside the panic hook) aborts under either strategy | `rust-unsafe-ffi-security/references/unsafe-contract.md` section 6 (1.81); `rust-debugging-profiling-observability/references/debuggers-and-crashes.md` section 4 (panic in the hook aborts) |
| `kit/CLAUDE.md.template` | `cargo test --workspace --all-features` | with the comment that `running 0 tests` in every binary is a failure | as above |
| `kit/AGENTS.section.md.template`, `kit/repo/.github/copilot-instructions.md` | safety-rule list "publishing and machine-wide state"; Copilot list without billing | "publishing, installing and machine-wide state"; Copilot adds "Claude API billing", as the section has | `BRANIAC.md` |
| `AGENTS.md` (root) | layout "skills ... (phase 2 onward)", "agents and slash commands (phase 3)"; "Where a toolchain is installed, compile the example"; version examples "CMake 3.24 or later" (a C++ leftover) | the current layout, `docs/reviews/kit-infrastructure.md` named; compile every example, on the Rust Playground (build, run, rustfmt, Clippy, Miri with both models) when no toolchain is installed, and say why when one could not be; "Rust 1.81 or later", "Cargo 1.97 or later", "edition 2024". The section "Instructions from a parent folder" is kept as it was | BRIEF.md "Compiling examples"; the review logs |
| `README.md` | 0.2.0 content: two skills, "Agents, commands, more skills ... come in later phases" | the shape of `braniac-cpp/README.md`: rules with `hot-path.md`, the hooks with the format and test-summary hooks, the 12 skills by area, the 11 commands, the 9 agents; and that a plugin install carries skills, commands, agents and hooks but not the ask rules, `BRANIAC.md` or the rules | `eng/check-kit.sh` counts; Claude Code "Add components to a plugin" (commands become `/<plugin>:<file>`; a plugin's components are skills, commands, agents, hooks, MCP and LSP servers, monitors, themes, output styles; "Claude Code doesn't load a `CLAUDE.md` at the plugin root") |
| `CHANGELOG.md` | last entry 0.2.0 | 0.3.0 entry modelled on braniac-cpp 0.4.0, with a "Final revision" bullet from the logs' final-revision sections | `docs/reviews/` |
| `docs/roadmap.md` | phase 3 "next"; phase 4 "planned"; "Compiling skill examples ... need the Rust toolchain installed" | phase 3 done (0.3.0) with its content; phase 4 folded into it; examples were compiled on the Playground and Compiler Explorer without a local toolchain | the review logs |
| `THIRD-PARTY-NOTICES.md` | dotnet-claude-kit only | adds "Consulted, not reproduced": `low-level-dev-skills` (MIT, chessMan; the seven skills whose `NOTICE.md` names it), the book collection, and the five unattributed guides behind `rust-idioms` | each skill's `NOTICE.md`; the pack's `LICENSE` and `website/index.html` (repository URL) |
| `braniac-rust.json`, `plugin.json` | 0.2.0; plugin description "advanced-rust-engineering and rust-idioms ... Agents and commands arrive in later phases" | 0.3.0 in both; description of the 12 skills, the hooks and the commands with their agents | AGENTS.md ("bump ... together") |

### Re-verified and found correct

**Every pointer in the commands, agents and `rust-code-review`** was opened and compared with the
step that cites it (`eng/check-kit.sh` checks backticked `.claude/...` paths; relative
`references/...` paths and section numbers were checked by hand against the skill each step
loads, after today's skill revisions): `rust-unsafe-ffi-security/SKILL.md` "Aliasing and pointers"
(a bold heading under "Rules"), `hot-path-and-review.md` sections 1, 2 and 4 (the review
checklist), `security-hardening.md` sections 2 to 6 and 8, `supply-chain-and-verification.md`
sections 1 to 3 and 5, `unsafe-contract.md` section 6, `ffi.md`, `drop-variance-panic-safety.md`,
`aliasing-and-provenance.md`; `rust-lock-free-concurrency/SKILL.md` "Choosing the mechanism" and
"Rules", `verification.md` "Review checklist" and "loom", `locks.md` "Measuring contention",
`memory-model-and-atomics.md` "Stating `Send` and `Sync` for your own type", `false-sharing.md`;
`rust-memory-allocators/SKILL.md` "Designing the allocation strategy for a service",
`hidden-allocations.md` "A test that fails when the hot path allocates", `review-checklist.md`
("Leak, growth or fragmentation?"), `os-memory.md`, `layout-and-zero-copy.md`;
`rust-async-io-networking/SKILL.md` "Choosing the mechanism" and "Rules",
`measuring-and-review.md` sections 1, 3 and 4, `tokio-runtime.md` sections 5, 7, 8, 9, 10 and 11,
`async-internals.md` sections 5 and 6, `protocols-and-codecs.md`;
`rust-compiler-codegen-build/SKILL.md` "What the compiler and the build cost on a hot path",
`codegen-control.md` sections 3 and 4, `measuring-and-review.md` section 4, `build-system.md`
sections 2 to 4, `pipeline-and-reading-output.md` (4.3, `cargo asm -p <crate> --lib <path>`),
`profiles-and-flags.md`; `rust-debugging-profiling-observability` `playbook-and-review.md`
sections 1 to 3 and 5 ("Measurement"), `benchmarking.md` sections 1 to 5,
`latency-measurement.md` sections 1 to 6, `profiling.md` sections 1, 2, 3 and 5,
`debuggers-and-crashes.md` sections 4 to 8 and 10 (the table of section 6), `ub-detection.md`
sections 2 to 4 and 6 (the `-Zmiri-many-seeds=0..32` CI row), `logging-and-telemetry.md`;
`rust-data-messaging/SKILL.md` "Choosing", `measuring-and-review.md` section 3,
`off-the-hot-thread.md`, `serde-and-json.md`, `parsers.md`, `binary-formats-and-evolution.md`;
`rust-embedded-os-systems` `linux-threads-and-timers.md`, `kernel-tuning.md`, `orchestration.md`;
`advanced-rust-engineering/SKILL.md` domains 5, 6, 9, 12 and 15, `low-latency-and-tail.md`
("The latency budget", "What costs time on a hot path", "Queueing", "Hot-path review
checklist"), `architecture-and-workspaces.md` ("API design", "Feature flags", "Semver
discipline"), `distributed-systems.md`, `testing-and-verification.md`,
`traits-and-type-system.md`, `ownership-and-lifetimes.md`; `rust-idioms/references/ownership.md`
(the borrow-checker table by error code), `testing.md`, `traits.md`;
`rust-design-patterns-std/references/api-and-anti-patterns.md` and
`low-latency-architecture.md` (thread-per-core, SPSC hand-offs). The `rust-code-review` log says
`rust-design-patterns-std` was named in prose only in five places; all five now use its path.

**Tool commands and options**, against the manuals read today:

- Cargo: `build.warnings` / `CARGO_BUILD_WARNINGS` stabilised in Cargo 1.97 (changelog), affects
  lint warnings of local packages only, `deny` stops at the first failing package unless
  `--keep-going`, and does not invalidate the build cache (Rust 1.97.0 release post: "doesn't
  invalidate the underlying build cache"); `--locked` fails on a missing or changing lock file;
  `cargo test` targets and `--doc` ("cannot be mixed with other target options"),
  `--all-targets` = `--lib --bins --tests --benches --examples`; `cargo bench` passes `--bench` to
  the harness and uses the `bench` profile; `CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS`;
  `--message-format=json` (`executable`); Cargo SemVer chapter: every major and
  possibly-breaking entry the review skill quotes, including "Major: capturing more generic
  parameters in RPIT", "Possibly-breaking change: adding any inherent items" and the
  minimum-Rust-version entry.
- cargo-nextest: exit code 4 on an empty run by default since 0.9.85 (2024-11-26); stress tests
  `--stress-count` and `--stress-duration` since 0.9.103 (2025-08-24); no doc tests.
- rustup: `RUSTUP_AUTO_INSTALL` (default 1; 1.28.1 changelog); `rustup set auto-install disable`
  exists too (not used in the kit).
- Miri README: `-Zmiri-tree-borrows`, `-Zmiri-many-seeds` (default range `0..64`), `cargo miri
  nextest run` cannot see races between tests and has no doc tests, installation through the
  `miri` component.
- rustfmt: `--file-lines` is unstable (`src/bin/main.rs`); `edition` defaults to 2015 when rustfmt
  runs directly, `cargo fmt` reads it from `Cargo.toml`, and `style_edition` is inferred from the
  edition (README, Configurations.md), which is why the format hooks pass `--edition`.
- Clippy 1.100.0 lint list (849 lints, extracted into name, group and level): the group and
  default level of the 60 lints named in `rust-code-review`, the rules and the commands match
  (and of the two of `unsafe-contract.md` the review skill points to);
  `future-size-threshold` default 16 384; `undocumented_unsafe_blocks` covers blocks and impls.
- cargo-audit: creates a missing lock file with `cargo update --workspace`. cargo-semver-checks:
  `--baseline-version`, `--baseline-rev`, `--baseline-root`, `--baseline-rustdoc`;
  `auto_trait_impl_removed` is `Major`, level `Deny`; what it does not catch (README).
- perf: `perf c2c record -g -- <cmd>` works as written: `perf_c2c__record` parses with
  `PARSE_OPT_KEEP_UNKNOWN` and passes `-g` on to `perf record` (`builtin-c2c.c`); the man page's
  own form is `perf c2c record -- -g ...`; `--stdio`, `--double-cl`; `perf report -i`,
  `--no-children`; `perf script -i`; `perf stat -e page-faults,minor-faults,major-faults`.
- Claude Code: `Bash(git:*)` is equivalent to `Bash(git *)`; compound commands are split and
  `timeout`, `time`, `nice`, `nohup`, `stdbuf`, `command`, `builtin`, `noglob` and bare `xargs`
  stripped before matching; `/usr/bin/git` and `bash -c` forms are not matched;
  `PowerShell(...)` rules have the same shape and match each command of a compound command;
  plugin commands are `/<plugin>:<file>`, agents `<plugin>:<name>`; `hooks`, `mcpServers` and
  `permissionMode` are ignored in plugin agent files (none is used).
- std: `AtomicPtr<T>` is `Send + Sync` for every `T` (in 1.100 a type alias of `Atomic<*mut T>`,
  `impl<T: AtomicPrimitive> Send/Sync for Atomic<T>`, `impl<T> AtomicPrimitive for *mut T`);
  `Error` message style ("concise lowercase sentences without trailing punctuation"; the source
  in `source()` or in `Display`, "but not both"; "expect as precondition"); `Drop` ("will likely
  abort", the wording `rules/error-handling.md` follows with "usually"); `Command::arg`.

**Rules against the skills and FACTS-RUST.md**: `std::hint::likely`/`unlikely` unstable and
`cold_path` stable (1.95); `CachePadded` 128 bytes on x86-64 and AArch64; every `Stdout` handle
shares one buffer behind a mutex; `Arc` counts with atomic operations; `overflow-checks` on in
dev and test, off in release and bench; SipHash 1-3 as the default hasher; `perf lock` is not a
Rust-mutex tool (no rule or command uses it); a `MutexGuard` across `.await` (Clippy
`await_holding_lock`, suspicious); `--no-capture` since 1.88 (the test-summary hook says so);
`static_mut_refs` deny by default in edition 2024; the extern "C" panic abort since 1.81;
`#[expect]` 1.81, `[lints]` Cargo 1.74, let chains 1.88 with edition 2024.

**Safety, per file**: every command states its git position (none, or for `/rust-review` and
`/rust-security-review` only the listed read-only commands with `--git`, never when started by
the agent itself); no command or agent installs, publishes, changes host settings or calls the
Claude API; every command or agent that runs `cargo +nightly` checks `rustup toolchain list` and
uses `RUSTUP_AUTO_INSTALL=0`; the four read-only agents (`rust-code-reviewer`,
`rust-security-auditor`, `rust-architect`, `rust-performance-analyst`) have
`disallowedTools: Write, Edit, NotebookEdit, Agent` and use Bash only to read (Clippy and
`cargo audit` only on code the caller says is trusted); the five editing agents disallow `Agent`;
every agent restates the git, billing, publishing and hook rules; model aliases only; no `hooks`,
`mcpServers` or `permissionMode` in agent files; no `name` in command files; descriptions are 544
to 781 characters (the listing truncates at 1,536).

**Root documents**: 12 skills, 10 rules, 9 agents, 11 commands, 10 hook scripts (7 hooks and 3
library scripts, as `eng/check-kit.sh` counts them) match `README.md`, the CHANGELOG, the roadmap
and `plugin.json`; the README skill table lists all 12 once.

### Run and measured on 2026-12-07

- The Rust blocks of `BRANIAC.md` (completed with the `AddrError` type it names and a test),
  `rules/coding-style.md` (DO and DON'T as two crates), `rules/error-handling.md` (DO and DON'T,
  the DON'T with a test that `70000` becomes `4464`), `rules/performance.md` (with a test),
  `rules/security.md` (the `Debug` pair and the arithmetic pair wrapped in functions, with a test)
  and `rules/testing.md`: 8 programs on the Rust Playground (stable 1.100.1, edition 2024, library
  with tests): all build and pass their tests; Clippy clean; rustfmt leaves every kit block
  unchanged. The only warning is `dead_code` on `ApiToken`'s field in the security fragment, which
  never reads the token (a fragment, not a program); the reformatting rustfmt proposed was in the
  test wrapper written for this run, not in the kit's text. No block contains `unsafe`, so none
  needed Miri.
- `pre-bash-guard.sh`, three runs each on Windows 11 with Git Bash and no `jq`, wall time of
  `bash pre-bash-guard.sh` with the JSON payload on stdin, on a machine busy with other work: a
  24,024-character command 1.8 to 2.0 s, an 87-character build-and-test command 0.43 to 0.85 s.
  Now in ADR-007.
- `bash eng/check-kit.sh`: "10 rules, 10 hook scripts, 12 skills, 9 agents, 11 commands OK".
  `bash eng/test-hooks.sh`: "123 cases OK (bash guard, billing guard, file protection, format
  hooks, test summary, compaction context)", run before and after these edits (no hook script was
  changed).
- The CHANGELOG's "Final revision" bullet was written last, from the "Final revision (2026-12-07)"
  sections of the eleven skills that have one (`rust-code-review`, new today, is revised in this
  log), as they stood at 20:18, when the last three (`rust-compiler-codegen-build`,
  `rust-debugging-profiling-observability`, `rust-design-patterns-std`) had appeared.

### Problems found outside these files (not edited)

Skills:

- `rust-debugging-profiling-observability/references/debuggers-and-crashes.md`, section 5: "A
  panic produces a core only with `panic = "abort"` (or a hook that calls
  `std::process::abort()` after reporting)". Under `panic = "unwind"` a panic that cannot unwind
  also aborts and leaves a core: one that would leave an `extern "C"` function (Rust 1.81, as
  `rust-unsafe-ffi-security/references/unsafe-contract.md` section 6 says) and a panic inside the
  panic hook (the same file's section 4). Suggest "An ordinary panic ...". `/rust-debug` now says
  this.
- `docs/reviews/rust-code-review.md`: the row "MSRV bumps not major ... Confirmed" misreads the
  cargo-semver-checks README (that sentence is about the tool's own releases); the skill text is
  corrected, the log row is not. Its section "Where the design-patterns skill is named in prose
  only" is out of date: all five places now use the path.

Hook scripts:

- `pre-bash-guard.sh` lets through `rustup toolchain uninstall <name>` (and `rustup uninstall`),
  `rustup component remove`, and `cargo uninstall`, which remove toolchains and tools every
  project on the machine uses (probed: exit 0). It also lets through `cargo install` and
  `rustup toolchain install`, which `BRANIAC.md` now makes the user's decision, and a
  `cargo +nightly ...` without `RUSTUP_AUTO_INSTALL=0`, which installs a missing nightly by itself.
  Each would need a rule and a case each way in `eng/test-hooks.sh`; whether to block or only
  document is the maintainer's decision.
- `inject-compact-context.sh`: its SAFETY lines do not carry the installing rule or
  `RUSTUP_AUTO_INSTALL=0`, and its VERIFY line has no `--locked` build. Suggest one line: "No
  installs outside the repo (`cargo install`, rustup toolchains and components); nightly commands
  with `RUSTUP_AUTO_INSTALL=0`."
- `hooks/hooks.json` (the plugin install) cannot carry the `Bash(git:*)` and `PowerShell(git *)` ask
  rules: Claude Code's plugin components do not include permission rules. The README now says a
  plugin install still needs steps 1 to 4.

The C++ kit (read only):

- `braniac-cpp/kit/.claude/hooks/README.md` has the same sentence this review corrected here:
  "`/usr/bin/git`, `bash -c 'git ...'` or a git command typed in PowerShell is not judged by the
  guard". The C++ guard also strips the path (`basecmd`) and follows `bash -c`, so it judges the
  first two; only the ask rules miss them.
- `braniac-cpp/kit/.claude/knowledge/decisions/007-command-word-guard.md`, Mitigations: "Where a
  form is not recognised at all (a force push through a `+` refspec, `git restore .`), it passes:
  the hook README lists those gaps". Both forms are blocked since the coordinator's follow-up of
  2026-11-30.
- `braniac-cpp/README.md` says nothing about what a plugin install leaves out (ask rules,
  `BRANIAC.md`, rules).

### Left unconfirmed

Nothing in the files above. The upstream's 7 s figure in ADR-007 is attributed to the project it
comes from, not restated as this kit's.

## Maintainer decision (2026-12-08)

The bash guard does not block `cargo install`, `cargo uninstall` or rustup's install and remove commands;
the maintainer chose to document these rather than enforce them. `BRANIAC.md` now has a rule against
removing what other projects use (`cargo uninstall`, `rustup toolchain uninstall`, `rustup component
remove`, `rustup target remove`), its guard sentence names what is not blocked, the hooks README records
the decision, and the compaction hook's safety line covers installs and removals.
