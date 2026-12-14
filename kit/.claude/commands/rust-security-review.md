---
description: "Security review of a Rust change, or of a path as it stands, against .claude/rules/rust/security.md and the rust-unsafe-ffi-security skill: trust boundaries, validation where input enters, size and nesting limits, checked arithmetic and casts, panics and unbounded work as denial of service, unsafe code and FFI, commands, queries and paths, secrets in source, Debug output and logs, cryptography and randomness, dependencies and build scripts, binary hardening, and what each check costs on a hot path. P0 to P3 findings with file:line, the risk and the fix, then a verdict. Read-only. --git lets it read the change with the read-only git commands this file lists. Use before merging code that touches external input, unsafe or FFI, secrets, cryptography, privileges or dependencies."
argument-hint: "[paths...] [--git [--base <ref> | --commit <sha> | --uncommitted]] [--as-is]"
---

Arguments: $ARGUMENTS

Review for security. Read-only: edit no file, apply no fix, never run `cargo fix` or
`cargo clippy --fix`. Style, naming and general design belong to `/rust-review`.

## 0. Rules for this run

- **Git:** the same rule as `.claude/commands/rust-review.md`, step 0. `--git` typed by the user
  in this command authorizes `git rev-parse`, `git status`, `git diff`, `git log`, `git show` and
  `git merge-base` for this run, in the forms of `rust-review.md` step 1, and nothing else.
  Without it, or when you started this review yourself, run no git command.
- A command a guard hook blocks is a question for the user. No Claude API, no installs, no
  scanners downloaded, no machine-wide settings changed.
- **Never copy a secret you find into the report**: name the file and line, never the value. A
  secret that reached the repository must be rotated; say so, and leave the history to the user.

## 1. Scope

- **A change** (default): the files named, a pasted diff, or with `--git` the change collected
  as `rust-review.md` step 1 describes. Findings are for what the change introduced.
- **A path as it stands** (`--as-is` with paths): the whole code under the paths is the subject.
- Nothing given: ask for the files, the diff, or `--git`.

Collect once: edition and `rust-version`; whether the crate is a library, a service or a tool,
and where it runs (network-facing, local, privileged); whether it forbids `unsafe`; the release
profile (`panic`, `overflow-checks`) and the `rustflags` in `.cargo/config.toml`; the dependency
manifest, `Cargo.lock`, and a `deny.toml` or `audit.toml` if there is one.

## 2. Load the checklist

Load `.claude/skills/rust-unsafe-ffi-security/SKILL.md` and read, before the matching step:
`references/security-hardening.md` (overflow, panics and unbounded work, secrets, cryptography,
mitigations, hot-path cost), the checklist in section 4 of `references/hot-path-and-review.md`
(every change that touches `unsafe` or FFI), and `references/supply-chain-and-verification.md`
(dependencies and build scripts). `.claude/rules/rust/security.md` is the rule each finding cites.

## 3. Review

1. **Map the trust boundaries**: every place in scope where bytes from outside the process
   enter: a socket, a file, a pipe, shared memory, an environment variable, the command line,
   configuration, a deserializer, a value or callback from C, a plug-in. List them with
   file:line. Each boundary gets every item below; the rest of the scope is scanned for the
   patterns that are findings anywhere (unchecked `as` casts, `unwrap` on parsed data, `sh -c`,
   `format!` into a query, `#[derive(Debug)]` on a secret holder).
2. **Secrets** (`security.md`, "Secrets"): none in source, `Cargo.toml`, `.cargo/config.toml`,
   tests, fixtures or a committed `.env`; a type that holds one has a hand-written `Debug` that
   prints a placeholder; none in a log, an error, a panic message or a `Debug` dump; how it is
   held in memory and compared (section 4 of `references/security-hardening.md`). Registry
   tokens are never read or printed.
3. **Input at the boundary** (`security.md`, "Input at trust boundaries"): turned into a type that
   holds only valid values, at one place; lengths, counts, nesting depth and total size bounded
   before allocating or deserializing (serde and parser limits:
   `.claude/skills/rust-data-messaging/references/serde-and-json.md`,
   `.claude/skills/rust-data-messaging/references/parsers.md`); `Command::arg` per argument, never
   `sh -c` with a formatted string; bound query parameters; a path from input checked to stay
   inside its directory (`Path::join` with an absolute argument replaces the whole path).
4. **Arithmetic and casts on untrusted values** (`security.md`, "Arithmetic on untrusted values";
   section 2 of `references/security-hardening.md`): `checked_*` or `saturating_*` on lengths,
   offsets and sizes, `try_from` instead of `as`. Overflow wraps in release by default, so a test
   in the dev profile does not show it.
5. **Panics and unbounded work** (section 3 of `references/security-hardening.md`): `unwrap`,
   `expect`, indexing, `unreachable!` and recursion on data a peer controls; stack overflow
   aborts the process and cannot be caught. In a library or a service each is a denial of
   service.
6. **`unsafe` and FFI** (`security.md`, "`unsafe` and FFI"): the checklist in section 4 of
   `references/hot-path-and-review.md`, every item, for every block in scope; for FFI also
   `references/ffi.md` of the same skill.
7. **Cryptography and randomness** (section 5 of `references/security-hardening.md`): no
   primitive or protocol of your own; secrets compared in constant time, never with `==`; keys,
   tokens and nonces from a cryptographically secure generator; certificate and host-name
   verification never switched off.
8. **Errors and logging** (`security.md`, "Logging and errors"): no secret, token, request or
   response body or personal data logged; errors that leave the trust boundary say what failed,
   not how the system is built.
9. **Dependencies and build scripts** (sections 1 to 3 of
   `references/supply-chain-and-verification.md`): each new crate's maintainer, licence and
   advisories checked; `build.rs` and procedural macros reviewed, because they run at build time
   with the user's rights; versions not widened and `Cargo.lock` not updated as a side effect; git
   dependencies pinned to a revision.
10. **The binary** (section 6 of `references/security-hardening.md`): a mitigation removed or a
    hardening setting weakened is a finding; a missing one is a proposal, never a change made
    here.
11. **On a hot path** (sections 1 and 2 of `references/hot-path-and-review.md`, section 8 of
    `references/security-hardening.md`): a check removed or replaced by `get_unchecked` "for
    speed" without a measurement and a `// SAFETY:` proof is a finding
    (`.claude/rules/rust/performance.md`). The answer to a measured cost is to make the check
    provable or move it to the boundary, not to delete it.

Read surrounding code when a finding depends on it: who calls this function, and with what.

Optional, read-only help, only on code the user trusts (compiling runs build scripts and
procedural macros):

- Clippy with the security-relevant lints for this run only, for example
  `cargo clippy --locked --workspace --all-targets -- -W clippy::undocumented_unsafe_blocks -W clippy::indexing_slicing -W clippy::arithmetic_side_effects -W clippy::cast_possible_truncation -W clippy::unwrap_used`
  (groups and meaning in `.claude/skills/rust-code-review/references/lints-and-tools.md`). A
  clean run narrows where to look; it proves nothing.
- `cargo audit`, and `cargo deny check` where the repo has a `deny.toml`, when the user has them
  installed and `Cargo.lock` exists (without a lock file `cargo audit` runs `cargo update` to
  create one). `cargo geiger` to find where the `unsafe` code in the dependency tree is.
- Fuzzing (`cargo fuzz`), Miri on the boundary's tests, Kani: propose them as
  `references/supply-chain-and-verification.md` describes; do not install or start them here.

## 4. Large scope in parallel

Up to about 15 files: review yourself. Larger: split by trust boundary or by crate and launch one
`rust-security-auditor` agent per part, all in one message. Give each: its files and the diff
text for them (agents run no git), the boundaries you mapped, the release profile and flags, the
dependency changes, and "read-only, no git, never print a secret's value".

## 5. Severity and verification

The scale of `.claude/skills/rust-code-review/SKILL.md`, as it applies to security:

| Priority | Meaning |
|---|---|
| **P0** | A defect reachable from input: undefined behaviour in `unsafe` or FFI, an unchecked length or offset, injection, a panic or unbounded allocation a peer can trigger in a library or service; a secret in the repository (it must be rotated) or in a log; verification switched off |
| **P1** | The same defect on a path nothing reaches yet; a panic on bad input in a command-line tool; a hardening setting removed; a new dependency unpinned or unchecked; a build script that reaches the network; a check removed from a hot path without a measurement |
| **P2** | Defence in depth missing where the risk is bounded; a proposal for a hardening setting the repo lacks |
| **P3** | Hygiene with no direct risk |

Re-check every P0 and P1 yourself: name the input that triggers it and the path it takes. What
you cannot show goes under Questions.

## 6. Report

```markdown
## Rust security review: <scope> (<n> files, edition <YYYY>, <service | library | tool>)
Trust boundaries: <list with file:line>

| # | P | Finding | Location |
|---|---|---|---|

### 1. [P0] <title>
`crates/gateway/src/decode.rs:123` · <rule section, e.g. "Arithmetic on untrusted values">
**Risk:** <what an attacker or a malformed input does, and what it gains>
**Fix:** <the change>
**Prove it:** <a unit test of the failure path, a property test or fuzz target, a Miri run, a check of the shipped binary>

### Questions
### Not checked
<what the review could not see: the shipped binary, the deployment, callers outside the scope, dependency versions in use>

**Verdict:** block (a P0) | fix before merge (a P1) | OK
```

This review is advisory and does not replace the team's own security review. Change no code; add
no line to `.claude/progress.log`. Offer the fixes as separate work, each security fix in its own
small change.
