# Changelog

## 0.3.0 (2026-12-07)

Round 3 and phase 3: the review items closed, the low-latency skills, the commands and agents, and a
final revision of every file.

- **Review items closed.** Every open item in the phase 2 review logs (`advanced-rust-engineering`,
  `rust-idioms`) was verified against a primary source and kept, corrected or removed; what cannot be
  settled from here (the origin of the guides `rust-idioms` replaced) is stated as such. Every table
  of numbers now cites its source, hardware and year (Intel's optimization manual, Agner Fog's
  tables, Jeff Dean's 2009 figures marked as order of magnitude), with the command that measures the
  same thing on the target.
- **New rule** `rules/hot-path.md`: no allocation, system call, blocking lock or log in the steady
  state, bounded queues, cache-friendly layout, static dispatch where the types are known, tail
  latency to p99.99 and the maximum.
- **Ten new skills**, each with a review log listing its sources, what was compiled and run, and the
  errors found in its inputs: `rust-memory-allocators`, `rust-lock-free-concurrency`,
  `rust-async-io-networking`, `rust-compiler-codegen-build`, `rust-debugging-profiling-observability`,
  `rust-unsafe-ffi-security`, `rust-embedded-os-systems`, `rust-data-messaging`,
  `rust-design-patterns-std` and `rust-code-review`. Inputs: primary documentation first, then the
  maintainer's book collection and the `low-level-dev-skills` pack as topic checklists (nothing
  copied; see each `NOTICE.md` and `THIRD-PARTY-NOTICES.md`). Examples were built and run on the Rust
  Playground (stable 1.100, edition 2024), checked with rustfmt and Clippy, `unsafe` code under Miri;
  code for other targets and quoted assembly came from Compiler Explorer (rustc 1.100.0). Each log
  lists what could not be compiled there and why.
- **Commands** (`kit/.claude/commands/`): `rust-review`, `rust-security-review`, `rust-validate`,
  `rust-fix-build`, `rust-hot-path-audit`, `rust-optimize`, `rust-benchmark`, `rust-debug`,
  `rust-feature`, `rust-refactor`, `rust-design`. Review commands read git only when given `--git`,
  and then only with read-only commands; nightly steps check `rustup toolchain list` and run with
  `RUSTUP_AUTO_INSTALL=0`, so a missing toolchain is reported, not installed.
- **Agents** (`kit/.claude/agents/`): `rust-code-reviewer`, `rust-security-auditor`,
  `rust-build-fixer`, `rust-low-latency-optimizer`, `rust-performance-analyst`,
  `rust-concurrency-specialist`, `rust-test-engineer`, `rust-debugger`, `rust-architect`.
- **Hooks:** `pre-edit-format-snapshot.sh` and `post-edit-format.sh` run `rustfmt` on an edited file
  with the crate's edition (read from `Cargo.toml` as Cargo reads it) only when the file was
  formatted before the edit; `post-test-summary.sh` tells Claude when a `cargo test` run ran no test
  in any binary, or which tests failed. The Bash guard was made stricter (force pushes through a `+`
  refspec, deleting remote refs, `git restore .`, `git branch -D`, `rm -rf` on a target with `..`, a
  leading `~` or a variable) and decodes JSON escapes when `jq` is missing, so multi-line commands
  parse the same way; the git ask rule also covers the PowerShell tool (`PowerShell(git *)`). All
  covered by `eng/test-hooks.sh`.
- **Final revision (2026-12-07).** A second, independent reviewer read every file again, re-verified
  the riskiest claims against primary sources and re-ran the examples on Rust 1.100.1, with Miri
  under Stacked and Tree Borrows for the blocks with `unsafe` (the logs name the few Miri cannot
  run, such as inline assembly); the review logs have a section
  "Final revision (2026-12-07)", and `docs/reviews/kit-infrastructure.md` covers the rules,
  commands, agents, the `rust-code-review` skill, hook documentation and root documents. The most
  important corrections:
  the multicast arbiter reported a packet that arrived inside a gap as lost when its hold store
  was full, and skipped a malformed packet's messages without reporting a gap (both fixed, with
  tests that fail on the old code), UDP may deliver a datagram twice (RFC 8085), and the io_uring
  accept example leaked every accepted descriptor (`rust-async-io-networking`); the exchange in
  Vyukov's MPSC `push` must be `AcqRel` (with `Relaxed`, `Release` or `Acquire` Miri reports a data
  race under both aliasing models), a public type whose automatic `Send` and `Sync` were unsound is
  now private, and there is no *stable* 128-bit atomic (`rust-lock-free-concurrency`); percentiles
  do not add, so the end-to-end p99 is measured, not summed, `perf lock` does not see a Rust mutex
  (futex tracing and off-CPU profiles instead), `Vec` does not guarantee the order in which it drops
  its elements, and on stable only `Vec` and `Box` take a custom allocator
  (`advanced-rust-engineering`); quick_cache documents a modified Clock-PRO, not S3-FIFO
  (`rust-data-messaging`); Docker's default seccomp profile allows `bpf` and `perf_event_open` to a
  container with `CAP_BPF` or `CAP_PERFMON`, and portable-atomic's `unsafe-assume-single-core` is
  unsound on multi-core systems (`rust-embedded-os-systems`); Tokio's default worker count is
  `available_parallelism()`, not the number of cores, and a bounded Tokio `mpsc` allocates as it
  fills (`rust-idioms`); "the default x86-64 target allows SSE2 only" holds for
  `x86_64-unknown-linux-gnu`, not for the Tier 1 Windows targets (SSE3, `cmpxchg16b`, LAHF/SAHF
  since Rust 1.78), the PGO recipe no longer deletes a directory outside the repo, and rustup's
  `llvm-tools` has no `llvm-profgen` (`rust-compiler-codegen-build`); bpftrace's `dw_ustack`
  arrived in 0.26, not 0.27, and Cargo's default stripping of debug information (1.77) was
  reverted on Windows in 1.77.1 (`rust-debugging-profiling-observability`); the slice
  `get_disjoint_mut` returns `Err` on a repeated index (only the `HashMap` one panics), and edition
  2024 denies references to a `static mut`, not the item itself (`rust-design-patterns-std`); crate
  versions brought to 2026-12-07 (tikv-jemallocator 0.8.0, rustls 0.23.48, getrandom 0.4.4, talc
  5.2.0, metrics 0.25.1 and others).
- **Also in the final revision:** many example blocks were not rustfmt output and were replaced by
  it (24 of 32 in `rust-memory-allocators`, 37 of 52 in `rust-idioms`, and others); `let _ =` on a
  `Result` now says why the error may be dropped, as `rules/error-handling.md` requires, and public
  example functions whose result is the point carry `#[must_use]`, as `rules/coding-style.md`
  asks (32 in `rust-compiler-codegen-build` alone). In the kit's own files: `BRANIAC.md` now makes
  installing (`cargo install`, rustup toolchains and components) and removing (`cargo uninstall`,
  `rustup toolchain uninstall`, `rustup component remove`, `rustup target remove`) the user's
  decision, documented rather than blocked by the guard (the maintainer's choice), says how a
  `cargo +nightly` command installs a missing toolchain by itself and how to stop it, and treats an
  empty test run as a failure; `rules/hot-path.md` adds that a bound does not make a Tokio channel
  allocation-free and that a `HashMap` whose keys churn needs room above its peak; the hook README
  no longer says the Bash guard misses `/usr/bin/git` and `bash -c 'git ...'` (it judges both; only
  the ask rules miss them); `rules/security.md` warns that `cmd.exe` and `.bat` files decode arguments their
  own way on Windows; the cargo-semver-checks notes no longer say it treats MSRV bumps as not major
  (that sentence of its README is about the tool's own releases).

## 0.2.0 (2026-11-26)

Phase 2: the maintainer's existing guides packaged and reviewed, and the language rules.

- `advanced-rust-engineering` skill: a new `SKILL.md` and the maintainer's 16 reference guides (ownership
  and lifetimes, traits and the type system, memory and allocation, concurrency and the memory model,
  async and runtimes, schedulers and the OS, compiler and codegen, performance tuning, low latency, HPC
  and parallelism, unsafe and FFI, distributed systems, Kubernetes and deployment, testing and
  verification, architecture and workspaces, code style). Reviewed against primary documentation; every
  correction is logged with its source in `docs/reviews/`. An unsound lock-free queue was made sound;
  examples that did not compile were fixed; unsourced timings and percentages were removed; crate
  versions and APIs were brought up to date. Each log states which files had a claim-by-claim check and
  which a read-through with spot checks.
- `rust-idioms` skill: ownership, traits, error handling, async and testing, each idiom tagged with the
  Rust version it needs. Written from scratch on the topics of five guides supplied by the maintainer
  with no stated author or licence; none of their text or code is reproduced.
- Examples compiled, run and Clippy-checked on the Rust Playground (Rust 1.100, edition 2024); `unsafe`
  examples checked under Miri. Examples that need crates the Playground lacks are marked as not compiled.
- Always-loaded language rules: `coding-style.md`, `error-handling.md`, `testing.md`, `performance.md`.

## 0.1.0 (2026-11-25)

Phase 1: the kit skeleton.

- `kit/.claude/braniac/BRANIAC.md`: safety rules (git, Claude API billing, publishing and machine-wide
  state), five foundations for Rust, verification commands. Toolchain facts checked against the
  official documentation on 2026-11-25.
- Rules: `00-braniac.md` (precedence), `security.md`, `git-workflow.md`, `hooks.md`, `agents.md`.
- Hooks: `pre-bash-guard.sh`, `protect-sensitive-files.sh`, `claude-billing-guard.sh`,
  `inject-compact-context.sh`; wired in `settings.json` and `hooks/hooks.json`.
- Templates: `AGENTS.md.template`, `AGENTS.section.md.template`, `CLAUDE.md.template`, Copilot and Cursor
  pointer files.
- `eng/check-kit.sh` and `eng/test-hooks.sh`.
