---
description: "Reviews a C++ change like a principal engineer: correctness and undefined behaviour, lifetime and memory safety, concurrency, error handling, API and ABI, tests, and the hot-path checklist where the code is declared hot. Reports only what the change introduced, as P0 to P3 findings with file:line, then a verdict. Read-only. Input: the files or paths to review, or --git to read the change with the read-only git commands this file lists. Use for review my change, PR review, or is this ready to merge."
argument-hint: "[paths...] [--git [--base <ref> | --commit <sha> | --uncommitted]] [focus]"
---

Arguments: $ARGUMENTS

Review a change and report what it introduced. Read-only: edit no file, apply no fix, run no build,
and never pass `--fix` to clang-tidy.

## 0. Rules for this run

- **Git.** `--git`, typed by the user in this command, authorizes these read-only commands for this
  run and nothing else: `git rev-parse`, `git status`, `git diff`, `git log`, `git show`,
  `git merge-base`, in the forms of step 1. No other git command (`blame`, `fetch`, `checkout`,
  `stash` included), and no option that writes a file (`git diff --output=<file>`). Claude Code may
  still ask the user to approve each call: the repo's `.claude/settings.json` asks before any `git`.
  Without `--git`, run no git command. When you started this review yourself, or another command
  sent you here, `--git` grants nothing: read the files or ask (`.claude/brainiac/BRAINIAC.md`, "Git:
  never without explicit authorization").
- No Claude API, no installs, no machine-wide settings. A command a guard hook blocks is a question
  for the user (`.claude/rules/hooks.md`).
- No C++ fact from memory: check it in the matching skill or mark it unverified. Cite a C++ Core
  Guidelines rule number only from the verified list in `.claude/skills/cpp-coding-standards/SKILL.md`.

## 1. Collect the change

With `--git` (first `git rev-parse --show-toplevel`, to confirm this is a repository):

| Mode | Commands |
|---|---|
| default: the branch against its base | Base: `--base <ref>`; else `main`, then `master`, whichever `git rev-parse --verify --quiet <name>` accepts; else ask. Then `git merge-base <base> HEAD`, `git log --oneline <base>..HEAD`, `git diff --stat <base>...HEAD`, `git diff <base>...HEAD`. Add uncommitted work: `git status --porcelain --untracked-files=all` and `git diff HEAD` |
| `--commit <sha>` | `git show --stat <sha>`, `git show <sha>` |
| `--uncommitted` | `git status --porcelain --untracked-files=all`, `git diff HEAD` |

`git diff A...B` shows the changes on `B` since the merge base of `A` and `B`; `git diff HEAD`
shows the working tree's changes against the last commit, staged or not. Neither shows untracked
files: read every file that `git status` marks `??` in full (`--untracked-files=all` lists the files
inside a new directory one by one).

Without `--git`: the paths given are the change. Ask once whether they are new files (everything in
scope) or which lines changed; if the user does not say, review the named files and state that in
the scope line. A diff pasted in the conversation is used as given. Nothing given: ask for the
files or the diff text, and mention `--git`.

Leave out generated code, build directories and vendored code (`third_party/`, `external/`,
`vendor/`) unless the change edits them on purpose.

## 2. Context, collected once

- **The standard** each changed target builds with (`.claude/rules/cpp/cpp-standard.md`): no fix may use
  a newer feature.
- The compilers and platforms the repo supports, its error strategy, whether it builds with
  `-fno-exceptions` or `-fno-rtti`, its test framework.
- The repo's own review rules: every `## Code Review Rules` section in `CLAUDE.md` and `AGENTS.md`,
  and `.claude/rules/`.
- **Hot or not.** A path is hot when the repo states a latency or throughput requirement for it, a
  benchmark covers it, a marker names it, or the user says so (`.claude/rules/cpp/hot-path.md`). If the
  change touches code that looks latency-critical and nothing says, ask once; otherwise write "no
  declared hot path" in the scope line.
- **Trust boundary.** Does the change read bytes from outside the process (network, file,
  environment, command line, a C API)?
- Size: files, lines added and removed.

## 3. Review in this order

Load `.claude/skills/code-reviewer-cpp/SKILL.md`: its finding format and its routing table say
which reference to read before writing a finding. Work down the list; never lead with style while
correctness is at risk.

1. **Correctness and undefined behaviour:** out-of-bounds access, signed overflow, uninitialised
   reads, invalid casts and aliasing, null and empty cases, off-by-one, integer conversions
   (`references/code-smell-catalog.md`, `references/defect-taxonomy.md`).
2. **Lifetime and memory safety:** views, references, iterators and lambda captures that outlive
   their owner; iterator and reference invalidation
   (`.claude/skills/cpp-stl/references/invalidation.md`); use after move; owning raw pointers;
   resources without RAII (`references/value-semantics-and-lifetime.md`).
3. **Concurrency:** data races, a `memory_order` with no comment saying why it is enough,
   `compare_exchange_weak` outside a loop, ABA, lock order, waits without a predicate, sleeps used as
   synchronisation (`.claude/skills/cpp-lock-free-concurrency/SKILL.md`, section 6).
4. **Error handling:** one strategy, no discarded failure, no empty `catch`, no exception leaving a
   destructor, `noexcept` only where true, nothing that throws in a `-fno-exceptions` build
   (`.claude/rules/cpp/error-handling.md`, `references/exception-safety.md`).
5. **API and ABI:** changed signatures, defaults, `noexcept` or enum values in public headers;
   members or virtual functions added to an exported class; inline code and templates in installed
   headers (`.claude/skills/cpp-computer-architecture/references/abi-and-calling-conventions.md`
   section 6, `.claude/skills/cpp-design-architecture/references/api-abi-boundaries.md`,
   `references/architecture-review-patterns.md`). An unintended break of a published API or ABI is a
   finding even when everything compiles.
6. **Security**, where the change crosses a trust boundary: sections 1 to 9 of
   `.claude/skills/cpp-security-hardening/references/security-review-checklist.md` on those lines.
   For depth, suggest `/cpp-security-review`.
7. **Hot path**, only where it is declared hot: the "Reading the diff" table and parts A to C of
   `.claude/skills/code-reviewer-cpp/references/hot-path-review.md`, with `.claude/rules/cpp/hot-path.md`.
   A cost is a hypothesis with a `Confirm` command; a race, a wrong ordering, ABA or a deadlock is a
   defect without any measurement.
8. **Tests:** new behaviour has tests, a bug fix has a test that fails without it, error paths and
   boundaries are covered, tests are deterministic (`.claude/rules/cpp/testing.md`, the checklist in
   `.claude/skills/cpp-testing/SKILL.md` section 7).
9. **Build and style:** CMake changes against the checklist in
   `.claude/skills/cpp-build-tooling/SKILL.md` section 5; naming and layout as the code around it;
   comments that say why (`.claude/brainiac/BRAINIAC.md`, "Comments and documentation"). Formatting
   belongs to `clang-format`, not to the review.

Mechanical help, optional and read-only: `clang-tidy -p <build-dir> <changed .cpp files>` when the
repo has a `.clang-tidy` and a `compile_commands.json`; for a large change,
`bash .claude/skills/code-reviewer-cpp/scripts/codebase-inventory.sh <dir>`. A tool's warning
becomes a finding only when the change introduced it.

## 4. Small inline, large in parallel

- Up to about 15 files or 600 changed lines: review it yourself in one pass.
- Larger: split by area (a library or a directory) and launch one `cpp-code-reviewer` agent per
  area, all in one message. Give each: its files and the diff text for them (agents run no git), the
  standard, the hot paths with their evidence, the trust boundaries, the repo's review rules, the
  order in step 3, and "read-only, no git". When the change adds or alters atomics, a lock-free
  structure or a locking scheme, also give that part to the `cpp-concurrency-specialist` agent with
  "report only, edit nothing".

## 5. Merge and verify

- Merge duplicates (same place, same fix), keeping every angle that found them.
- Keep only what the change introduced: problems on added or modified lines, and existing code
  whose behaviour the change breaks (a caller that relied on a removed guarantee). Older problems go
  under "Noticed outside the change", five lines at most, without a priority.
- Re-check every P0 and P1 against the code yourself and write the scenario in which it bites.
  Drop what you cannot show.

| Priority | Meaning (`code-reviewer-cpp` severity in brackets) |
|---|---|
| **P0** | (Blocker) Undefined behaviour, a memory-safety or security defect, a data race, a wrong memory ordering, a reachable deadlock or data loss, on a path that can execute; a sanitizer report until it is shown to be false; a measured breach of a stated budget. Blocks the merge |
| **P1** | (Major) The same kinds of defect on a path nothing reaches yet; an ownership or resource flaw; an unintended API or ABI break; new behaviour or a bug fix without a test; on a declared hot path, a new allocation, system call, lock, blocking call or log statement that has not been measured |
| **P2** | (Minor) A bounded maintainability cost; an unmeasured layout, dispatch or branch concern on a hot path |
| **P3** | (Nit) Cosmetic; one line, no debate |

## 6. Report

```markdown
## C++ review: <scope> (<n> files, +<added>/-<removed>, C++<NN>, <compilers>)
Base: <ref and merge-base, or "files named by the user"> · Hot path: <paths and evidence, or none declared> · Trust boundary: <where, or none>

| # | P | Finding | Location |
|---|---|---|---|

### 1. [P0] <title>
`path/to/file.cpp:123` · <correctness | lifetime | concurrency | errors | API/ABI | security | hot path | tests | build>
**Mechanism:** <why it fails: the causal chain>
**Scenario:** <when it bites in this code>
**Fix:** <the change; a short sketch when it helps>
**Confirm:** <for costs and suspected UB: the test, sanitizer run or command that proves it>

### Tests and checks
- <what the change's tests cover, what is missing>
- Run: <clang-tidy on n files, or nothing>. Not run: build, tests, sanitizers (this review is read-only).

### Noticed outside the change (not findings)

### Good in this change
<what to keep, with the same evidence standard as a finding>

**Verdict:** block (a P0) | fix before merge (a P1) | approve with comments (P2 and P3 only) | approve
```

End by offering fixes as separate work, by number: build errors through `/cpp-fix-build`, structure
through `/cpp-refactor`, a hot-path cost through `/cpp-optimize`, a crash or race through
`/cpp-debug`. Change nothing during the review, and add no line to `.claude/progress.log`.
