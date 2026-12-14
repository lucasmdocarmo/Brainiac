# Supply chain, fuzzing and verification

Who checks the code you did not write, how far each checking tool sees, and what it does not
prove. Checked on 2026-11-30 against each tool's own documentation and repository (RustSec
and `cargo-audit`, `cargo-deny`, `cargo-vet`, `cargo-geiger`, `cargo-auditable`, the Cargo
book's configuration, resolver, lints and unstable chapters, the Rust Fuzz Book, docs.rs for
`libfuzzer-sys`, `arbitrary` and `proptest`, the READMEs of `bolero`, Kani, Prusti, Creusot,
Verus and Flux, the Miri README and the nextest documentation), with versions and dates
from the crates.io and GitHub APIs (versions re-checked on 2026-12-07). Commands are the
user's to run; they were checked
against the manuals and not executed. Installing any of these tools is the user's step.

## 1. Build scripts and procedural macros run code

A dependency with a `build.rs` or a procedural macro executes arbitrary code at build time
with the rights of whoever builds: the developer's machine and the CI runner, with their
credentials. That is the most direct supply-chain risk in Rust, and no scanner removes it.
What does reduce it:

- **Fewer dependencies**, each chosen deliberately (`.claude/rules/rust/security.md`). Cargo
  1.100 adds a built-in `unused_dependencies` lint (group `style`, warn) in its new
  `[lints.cargo]` table, which finds dependencies no target uses.
- **A delay before new versions are used.** Cargo 1.100 introduced a minimum publish age
  ("dependency cooldown"): with `registry.global-min-publish-age = "7 days"` (or
  `registries.<name>.min-publish-age`) in `.cargo/config.toml`, the resolver ignores
  versions published more recently, unless they are already in `Cargo.lock`
  (`resolver.incompatible-publish-age`, default `deny`). A compromised release then has a
  week to be noticed and yanked before your next update picks it up. It is a repository
  decision: it also delays security fixes; the resolver chapter describes taking one early
  by setting `resolver.incompatible-publish-age = "allow"` for that update together with
  `cargo update --precise`.
- **A lock file and `--locked`** in CI and release builds, so that what was reviewed is what
  is built (`.claude/skills/rust-compiler-codegen-build/references/build-system.md`).
- **Review of build scripts and proc macros** when they are added or change: cargo-vet
  (section 3) makes that review a recorded, shared step. `cargo-deny`'s `[bans.build]`
  checks can list the crates allowed to have build scripts and flag native executables and
  scripts shipped in crates; its own documentation stresses that this does not detect
  malicious Rust code.

## 2. Known vulnerabilities: RustSec, `cargo-audit`, `cargo-deny`

The RustSec Advisory Database collects advisories for crates on crates.io. Besides
vulnerabilities it records informational advisories of three kinds: `unsound` (a safe API
that can cause undefined behaviour), `unmaintained`, and `notice`. Yanked versions are
reported by the tools as well.

- **`cargo audit`** (0.23.0) checks `Cargo.lock` against the database. Its README warns to
  run it only on projects you trust: without a lock file it runs `cargo update` to create
  one, and Cargo can run code from the project. `cargo audit bin <path>` checks a compiled
  binary: exactly when the binary was built with `cargo auditable`, partially otherwise
  (it then recovers some dependencies from panic messages and misses C code). Ignored
  advisories go in `audit.toml` or `--ignore`, each with a reason.
- **`cargo deny check`** (0.22.3) checks advisories, licences, bans (duplicate versions,
  forbidden crates, wildcard requirements, build scripts) and sources (allowed registries
  and git URLs) from a `deny.toml`. Its configuration changed: the old `vulnerability`,
  `unsound`, `notice` and `severity-threshold` keys under `[advisories]`, and `unlicensed`,
  `deny`, `copyleft`, `allow-osi-fsf-free` and `default` under `[licenses]`, were removed
  and now produce errors. Today every vulnerability fails the check; `unmaintained` and
  `unsound` take `all`, `workspace` (the default: direct dependencies only), `transitive`
  or `none`; licences are denied unless listed in `allow`; and an `ignore` entry can carry
  a `reason` and an `expiry`.

A current-style `deny.toml` (not executed; keys checked against the cargo-deny
documentation):

```toml
[advisories]
unmaintained = "all"
unsound = "all"
yanked = "deny"
ignore = [
    { id = "RUSTSEC-0000-0000", reason = "the affected API is not used", expiry = "2027-03-31" },
]

[licenses]
allow = ["MIT", "Apache-2.0", "BSD-3-Clause", "ISC", "Unicode-3.0"]

[bans]
multiple-versions = "warn"
wildcards = "deny"

[sources]
unknown-registry = "deny"
unknown-git = "deny"
```

(`RUSTSEC-0000-0000` is the placeholder the cargo-deny documentation uses; an entry names a
real advisory.)

## 3. Human review: `cargo-vet` and `cargo-geiger`

- **`cargo vet`** (0.10.3, Mozilla) records that a person audited each dependency version
  (or the diff from an audited version) against named criteria; the built-in ones are
  `safe-to-run` and `safe-to-deploy`, and a project can add its own (for example a
  cryptography review). Audits can be imported from organisations you trust, so the work is
  shared. Existing dependencies start as exemptions, so adoption is incremental; from then
  on CI fails when unaudited code enters the build graph.
- **`cargo geiger`** (0.14.0; the repository moved to `geiger-rs/cargo-geiger`) counts
  `unsafe` usage in a crate and its dependencies. Its README says it does not decide whether
  code is insecure; it is input for an audit, to find where the unsafe code is.

## 4. What is in the shipped binary: `cargo-auditable` and SBOMs

- **`cargo auditable build --release`** (0.7.8) embeds the dependency list as compressed
  JSON in a linker section (`.dep-v0`); its README puts the size at under 4 kB even for
  400+ dependencies. `cargo audit bin`, Trivy, Grype, Syft and osv-scanner read it, so a
  deployed binary can be checked for advisories published after it was built.
- **SBOMs**: `cargo-cyclonedx` (0.5.10) writes a CycloneDX SBOM of all the project's
  dependencies.
  Cargo's own `-Z sbom` (unstable, nightly) writes SBOM *precursor* files
  (`<artifact>.cargo-sbom.json`) next to each artifact, with the dependencies, target,
  features and compiler that built it, for SBOM tools to consume.

## 5. Fuzzing

Fuzzing is the tool that finds the inputs nobody wrote a test for, and for code with
`unsafe` it is how Miri and the sanitizers get interesting inputs to check.

| Tool | Version | Engine | Notes from its documentation |
|---|---|---|---|
| `cargo fuzz` + `libfuzzer-sys` | 0.13.2, 0.4.13 | libFuzzer, in process | needs a nightly compiler (it uses `-Z` flags for the sanitizer) and a C++ compiler; the README lists x86-64 and AArch64 Unix-like systems, the Fuzz Book also Windows with MSVC's AddressSanitizer |
| `afl` (`cargo afl`) | 0.19.2 | AFL++ | needs a seed corpus; its `fuzz!` macro turns a panic into `process::abort` so that AFL sees a crash |
| `honggfuzz` | 0.5.63 | honggfuzz | maintained in `rust-fuzz` |
| `bolero` | 0.13.7 | a front end (`bolero::check!`, `cargo bolero`) | fuzzing and property testing from one harness written as a test |
| `arbitrary` | 1.5.0 | none: turns bytes into typed values | the `Arbitrary` derive needs the crate's `derive` feature |
| `proptest` | 1.12.0 | property testing with strategies | runs in ordinary `cargo test` |

How to make fuzzing find security bugs, not just crashes:

- **Fuzz every decoder of external bytes**, at the level where bytes enter (the exported
  FFI function included), and the safe wrappers of unsafe code with arbitrary call sequences.
- **Check properties**, not only "no crash": a round trip, agreement with a simple reference
  implementation, invariants after every operation (`references/security-hardening.md` has a
  harness with two properties).
- **Run the corpus under the strongest oracle available**: debug assertions on, overflow
  checks on, AddressSanitizer (the reason cargo-fuzz needs nightly, per the Fuzz Book), and
  periodically the corpus replayed under Miri as a test, for code with `unsafe`.
- **Rejecting inputs**: with `libfuzzer-sys` a target may return `Corpus::Reject` to keep an
  input out of the corpus (returning `()` keeps it). In libFuzzer's C interface the same
  is a return value of `-1`; the LLVM documentation reserves every value other than 0 and
  `-1`.
- **Keep the corpus and the crashes as regression tests** in the repository, replayed by
  `cargo test` without the fuzzer.

## 6. Dynamic checking of unsafe code: Miri and sanitizers

- **Miri** is the first tool for any `unsafe` code: it runs tests under an interpreter that
  checks the Reference's undefined behaviour list, aliasing under Stacked Borrows (default)
  or Tree Borrows, data races, and leaks. The user installs it
  (`rustup +nightly component add miri`) and runs `cargo +nightly miri test`. Use
  `-Zmiri-tree-borrows` in a second run, `-Zmiri-strict-provenance` where the code needs no
  integer-to-pointer casts, and `-Zmiri-many-seeds` for code with threads. With nextest
  (`cargo miri nextest run`), each test runs in its own process. Limits: a clean run covers
  only the executed paths, foreign functions are mostly unsupported (`references/ffi.md`),
  and it is far slower than native execution. Depth on Miri's flags belongs to the
  debugging skill of this kit (`rust-debugging-profiling-observability`).
- **Sanitizers** (nightly): `-Zsanitizer=address`, `memory`, `thread`, `leak`, `hwaddress`,
  `realtime` and others, usually with `-Zbuild-std` and an explicit `--target`. There is no
  `-Zsanitizer=undefined`: several checks that UBSan adds to C (array bounds; integer and
  shift overflow, when overflow checks are on) are part of Rust's own semantics. Sanitizers
  see what Miri cannot: the C code in the same process.
- **Concurrency**: loom and shuttle explore thread interleavings of code written against
  their APIs (`.claude/skills/rust-lock-free-concurrency/references/verification.md`).

## 7. Static verification (outline)

These prove properties for all inputs within their limits, which no test can. Each needs
specifications and expertise; use them for small, critical unsafe kernels and parsers.

| Tool | State (2026-11-30) | What it does |
|---|---|---|
| Kani (`kani-verifier` 0.68.0, AWS) | maintained; installs on x86-64 Linux and macOS (Intel and Apple Silicon) | bit-precise bounded model checking of Rust: proves the absence of panics, overflow and several kinds of undefined behaviour, and user assertions, for every input up to loop bounds. Its feature table lists data races, unaligned raw-pointer dereferences and aliasing violations as not checked, and concurrency as out of scope |
| Prusti (now `prusti/prusti`) | maintained; describes itself as a prototype | deductive verifier on the Viper infrastructure; proves absence of overflow and panics, and contracts |
| Creusot (`creusot-rs/creusot`) | maintained | deductive verifier working through the Why3 platform; panics, overflows, assertions, and functional contracts |
| Verus (`verus-lang/verus`) | maintained; "under active development", supports a subset of Rust | SMT-based verification of specifications, including code that manipulates raw pointers |
| Flux (`flux-rs/flux`) | maintained | refinement types for Rust |

A Kani harness has this shape (not compiled: Kani is not on the Playground; `kani::proof`,
`kani::any` for arrays and `kani::assume` checked against Kani's README and tutorial):

```rust,ignore
#[cfg(kani)]
mod proofs {
    #[kani::proof]
    fn parse_never_panics_on_short_input() {
        let bytes: [u8; 8] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= bytes.len());
        // The property is "no panic"; an `Err` for bad input is a correct result.
        let _ = crate::parse(&bytes[..len]);
    }
}
```

## 8. The toolchain items of the guideline

- **rustup** installs toolchains and components; `miri` is a component of the nightly
  toolchain, and Miri also uses `rust-src` (rustup book). The user runs it.
- **cargo** builds, and its `--locked`, `[lints]`, `[lints.cargo]` and publish-age settings
  are the supply-chain controls of section 1.
- **clippy** carries the unsafe-hygiene lints listed in `references/unsafe-contract.md`;
  **rustfmt** keeps diffs of unsafe code small and reviewable.
- **rust-analyzer** runs `cargo check` on save by default; setting
  `rust-analyzer.check.command` to `"clippy"` shows Clippy's diagnostics, the unsafe lints
  included, in the editor.
- **miri** and **cargo-nextest**: section 6.

## 9. A CI layout for a crate with `unsafe` or FFI

| Stage | Runs | Fails on |
|---|---|---|
| every change | `cargo clippy` with the lints of `references/unsafe-contract.md`; tests; `cargo deny check`; `cargo vet` where adopted | any warning in unsafe modules, an unaudited dependency, an advisory |
| every change touching `unsafe` | `cargo +nightly miri test` with Stacked Borrows and again with Tree Borrows | any Miri error |
| nightly job | fuzz targets for a fixed time per target; the corpus replayed under Miri and AddressSanitizer | a new crash or a property failure |
| release | build with `--locked` and `cargo auditable`; `cargo audit bin` on the artifact; binary checks (`references/security-hardening.md` section 6) | an advisory, a missing mitigation |
| weekly | `cargo audit` on the lock file of every released version | a new advisory |

## 10. Sources

- RustSec (rustsec.org), advisory-db README; `cargo-audit` README; cargo-deny documentation
  (advisories, licenses, bans, sources); cargo-vet book (how it works, audit criteria);
  cargo-geiger README; cargo-auditable README.
- Cargo book: configuration (`registry.global-min-publish-age`,
  `registries.<name>.min-publish-age`, `resolver.incompatible-publish-age`), resolver
  (publish age), lints (`unused_dependencies`), unstable features (`sbom`); Rust 1.100.0
  release notes (Cargo section).
- Rust Fuzz Book (cargo-fuzz setup, afl tutorial); cargo-fuzz README; docs.rs
  `libfuzzer-sys` 0.4.13 (`fuzz_target!`, `Corpus`), `arbitrary` 1.5.0, `proptest` 1.12.0;
  bolero README.
- Miri README; nextest documentation (Miri integration); Unstable Book (`sanitizer`).
- READMEs of Kani (and its installation guide and Rust feature support page), Prusti,
  Creusot, Verus, Flux; repository state from the GitHub API.
- rustup book (components); rust-analyzer configuration reference.
