---
description: "Reviews a Rust change like a principal engineer: soundness of every unsafe block and unsafe impl Send or Sync, lifetimes and ownership, error handling and panics, concurrency and atomic orderings, async (blocking, locks across .await, cancellation), public API and semver, tests, dependencies and build scripts, and the hot-path checklist where the code is declared hot. Reports only what the change introduced, as P0 to P3 findings with file:line, then a verdict. Read-only. Input: the files or paths to review, or --git to read the change with the read-only git commands this file lists. Use for review my change, PR review, or is this ready to merge."
argument-hint: "[paths...] [--git [--base <ref> | --commit <sha> | --uncommitted]] [focus]"
---

Arguments: $ARGUMENTS

Review a change and report what it introduced. Read-only: edit no file, apply no fix, and never
run `cargo fix` or `cargo clippy --fix`.

## 0. Rules for this run

- **Git.** `--git`, typed by the user in this command, authorizes these read-only commands for
  this run and nothing else: `git rev-parse`, `git status`, `git diff`, `git log`, `git show`,
  `git merge-base`, in the forms of step 1. No other git command (`blame`, `fetch`, `checkout`,
  `stash` included), no option that writes a file (`git diff --output=<file>`), and no tool
  that reads git for you (`cargo semver-checks --baseline-rev`). Claude Code may still ask the
  user to approve each call: the repo's `.claude/settings.json` asks before any `git`. Without
  `--git`, run no git command. When you started this review yourself, or another command sent
  you here, `--git` grants nothing: read the files or ask (`.claude/brainiac/BRAINIAC.md`, "Git:
  never without explicit authorization").
- No Claude API, no installs, no toolchain changes, no machine-wide settings. A command a guard
  hook blocks is a question for the user (`.claude/rules/hooks.md`).
- No Rust fact from memory: confirm it in the skill the area names, the standard library
  documentation or the Reference, or mark it "unverified".

## 1. Collect the change

With `--git` (first `git rev-parse --show-toplevel`, to confirm this is a repository):

| Mode | Commands |
|---|---|
| default: the branch against its base | Base: `--base <ref>`; else `main`, then `master`, whichever `git rev-parse --verify --quiet <name>` accepts; else ask. Then `git merge-base <base> HEAD`, `git log --oneline <base>..HEAD`, `git diff --stat <base>...HEAD`, `git diff <base>...HEAD`. Add uncommitted work: `git status --porcelain --untracked-files=all` and `git diff HEAD` |
| `--commit <sha>` | `git show --stat <sha>`, `git show <sha>` |
| `--uncommitted` | `git status --porcelain --untracked-files=all`, `git diff HEAD` |

`git diff A...B` shows the changes on `B` since the merge base of `A` and `B`; `git diff HEAD`
shows the working tree's changes against the last commit, staged or not. Neither shows untracked
files: read every file that `git status` marks `??` in full (`--untracked-files=all` lists the
files inside a new directory one by one).

Without `--git`: the paths given are the change. Ask once whether they are new files
(everything in scope) or which lines changed; if the user does not say, review the named files
and say so in the scope line. A diff pasted in the conversation is used as given. Nothing given:
ask for the files or the diff text, and mention `--git`.

Leave out `target/`, code a build script or a code generator wrote (prost, bindgen and
cbindgen output, anything under `OUT_DIR`), and vendored crates (`vendor/`), unless the change
edits them on purpose. Read a `Cargo.lock` change for which crates and versions moved, not line
by line.

## 2. Context, collected once

- **Edition and `rust-version`** of each changed crate, and `rust-toolchain.toml`: no fix may
  use a feature they do not allow.
- **Lint configuration**: `[lints]`, `[workspace.lints]`, `clippy.toml`; whether the crate has
  `unsafe_code = "forbid"`.
- **Who depends on it**: a published library, a crate other workspace members use, or a binary.
  Semver findings depend on it.
- Its error crates, async runtime and test runner (`cargo test` or cargo-nextest).
- The repo's own review rules: every `## Code Review Rules` section in `CLAUDE.md` and
  `AGENTS.md`, and `.claude/rules/`.
- **Hot or not.** A path is hot when the repo states a latency or throughput requirement for it,
  a benchmark covers it, a marker names it, or the user says so (`.claude/rules/rust/hot-path.md`). If
  the change touches code that looks latency-critical and nothing says, ask once; otherwise
  write "no declared hot path" in the scope line.
- **Trust boundary.** Does the change read bytes from outside the process (network, file,
  environment, command line, FFI)?
- Size: crates, files, lines added and removed.

## 3. Review

Load `.claude/skills/rust-code-review/SKILL.md`. Its contract, scale and finding format apply,
and its areas set the order: soundness of `unsafe`, lifetimes and ownership, errors and panics,
concurrency and orderings, async, public API and semver, tests, dependencies and build scripts,
then security where the change crosses a trust boundary. Read the file each area names before
writing a finding of that kind. On a declared hot path, also its "Hot-path checklist". Never
lead with style while soundness is at risk.

Mechanical help, optional, only on code the user trusts (compiling runs the change's build
scripts and procedural macros):

- `cargo clippy --locked --workspace --all-targets --all-features`, with extra lints for this
  run only as `.claude/skills/rust-code-review/references/lints-and-tools.md` shows
  (`-- -W clippy::<lint>`).
  `--locked` makes Cargo stop rather than rewrite `Cargo.lock`. A warning becomes a finding only
  when the change introduced it.
- `cargo semver-checks`, when the user has it installed and others depend on the crate; its
  default baseline is the crate's latest release on crates.io (not yanked, not newer than the
  version in `Cargo.toml`), `--baseline-root <dir>` uses a copy on disk. `--baseline-rev` reads
  git: not without the user's authorization for it.

## 4. Small inline, large in parallel

- Up to about 15 files or 600 changed lines: review it yourself in one pass.
- Larger: split by area (a crate or a module) and launch one `rust-code-reviewer` agent per
  area, all in one message. Give each: its files and the diff text for them (agents run no git),
  the edition and `rust-version`, the lint configuration, who depends on the crate, the hot paths
  with their evidence, the trust boundaries, the repo's review rules, and "read-only, no git, no
  tool runs unless I say the code is trusted". When the change adds or alters atomics, an
  `unsafe impl Send` or `Sync`, a lock-free structure or a locking scheme, also give that part to
  the `rust-concurrency-specialist` agent with "report only, edit nothing".

## 5. Merge and verify

- Merge duplicates (same place, same fix), keeping every angle that found them.
- Keep only what the change introduced: problems on added or modified lines, and existing code
  whose behaviour the change breaks (a caller that relied on a removed guarantee, an `unsafe`
  block whose invariant a safe edit in the module no longer keeps). Older problems go under
  "Noticed outside the change", five lines at most, without a priority.
- Re-check every P0 and P1 against the code yourself and write the scenario in which it bites.
  What you cannot show goes under Questions.
- Priorities as the review skill's "Severity and verdict" defines them: **P0** Blocker
  (undefined behaviour or unsoundness safe code can reach, a race, a wrong ordering, a reachable
  deadlock, a panic input can trigger in a library or service, a security defect, a Miri or
  sanitizer report, a measured budget breach); **P1** Major; **P2** Minor; **P3** Nit.

## 6. Report

```markdown
## Rust review: <scope> (<n> crates, <n> files, +<added>/-<removed>, edition <YYYY>, rust-version <x.y or none>)
Base: <ref and merge-base, or "files named by the user"> · Hot path: <paths and evidence, or none declared> · Trust boundary: <where, or none> · Used by: <published | workspace crates | binary>

| # | P | Finding | Location |
|---|---|---|---|

### 1. [P0] <title>
`crates/feed/src/book.rs:123` · <unsafe | ownership | errors | concurrency | async | API/semver | tests | dependencies | security | hot path>
**Mechanism:** <why it fails: the causal chain, and the rule it breaks>
**Scenario:** <when it bites in this code>
**Fix:** <the change; a short sketch when it helps>
**Confirm:** <for costs and suspected undefined behaviour: the test, Miri or loom run, or command>

### Tests and checks
- <what the change's tests cover, what is missing>
- Run: <Clippy on n crates, cargo semver-checks, or nothing>. Not run: build, tests, Miri, sanitizers (this review is read-only).

### Questions
<suspicions the code alone cannot settle, each with what would settle it>

### Noticed outside the change (not findings)

### Good in this change
<what to keep, with the same evidence standard as a finding>

**Verdict:** block (a P0) | fix before merge (a P1) | approve with comments (P2 and P3 only) | approve
```

End by offering fixes as separate work, by number: build errors through `/rust-fix-build`,
structure through `/rust-refactor`, a hot-path cost through `/rust-optimize`, a crash, race or
undefined behaviour through `/rust-debug`. Change nothing during the review, and add no line to
`.claude/progress.log`.
