---
description: "Security review of a C++ change, or of a path as it stands, against .claude/rules/cpp/security.md and the cpp-security-hardening skill: trust boundaries, memory safety where input enters, checked arithmetic, format strings, commands, paths and queries, secrets and logging, cryptography and randomness, hardening flags and dependencies, and what each check costs on a hot path. P0 to P3 findings with file:line, the risk and the fix, then a verdict. Read-only. --git lets it read the change with the read-only git commands this file lists. Use before merging code that touches external input, secrets, cryptography, privileges or build hardening."
argument-hint: "[paths...] [--git [--base <ref> | --commit <sha> | --uncommitted]] [--as-is]"
---

Arguments: $ARGUMENTS

Review for security. Read-only: edit no file, apply no fix, never pass `--fix` to clang-tidy. Style,
naming and general design belong to `/cpp-review`.

## 0. Rules for this run

- **Git:** the same rule as `.claude/commands/cpp-review.md`, step 0. `--git` typed by the user in
  this command authorizes `git rev-parse`, `git status`, `git diff`, `git log`, `git show` and
  `git merge-base` for this run, in the forms of `cpp-review.md` step 1, and nothing else. Without
  it, or when you started this review yourself, run no git command.
- A command a guard hook blocks is a question for the user. No Claude API, no installs, no scanners
  downloaded, no machine-wide settings changed.
- Never copy a secret you find into the report: name the file and line, never the value.

## 1. Scope

- **A change** (default): the files named, a pasted diff, or with `--git` the change collected as
  `cpp-review.md` step 1 describes. Findings are for what the change introduced.
- **A path as it stands** (`--as-is` with paths): the whole code under the paths is the subject.
- Nothing given: ask for the files, the diff, or `--git`.

Collect once: the standard, the compilers and platforms, whether the code is a library or a
service, where it runs (network-facing, local tool, privileged), the release build flags (preset,
`compile_commands.json`), and the dependency manifest (`vcpkg.json`, `conanfile`, `FetchContent`).

## 2. Load the checklist

Load `.claude/skills/cpp-security-hardening/SKILL.md` and read
`.claude/skills/cpp-security-hardening/references/security-review-checklist.md`. It follows
`.claude/rules/cpp/security.md` section by section and points to the reference file behind each item.

## 3. Review

1. **Map the trust boundaries** (checklist section 1): every place in scope where bytes from outside
   the process are read: socket, file, pipe, shared memory, environment, command line,
   configuration, the result of a C API or a plug-in. List them with file:line. Each boundary gets
   every item below; the rest of the scope is scanned for the patterns of checklist section 9.
2. **Secrets** (section 2): none in source, CMake files, presets, tests or fixtures; none in a log,
   an exception message, an assertion or an error returned to a caller; held in memory as
   `references/input-handling.md` describes.
3. **Memory safety at the boundary** (section 3): one validation point; validated types past it;
   lengths compared with what remains; no overlay of a struct on received bytes; views that do not
   outlive their buffer (`references/input-handling.md`, `references/memory-safety-bug-classes.md`).
4. **Arithmetic on untrusted values** (section 4): sizes, offsets and counts checked before the
   operation, not after; no signed and unsigned mixing; narrowing checked.
5. **Commands, format strings, paths, queries** (section 5): no command line built from input, the
   format is always a literal, paths from input are refused or confined, queries use bound
   parameters.
6. **Cryptography and randomness** (section 6): a maintained library at its highest level, peer and
   host name verified, constant-time comparison of secrets, randomness from the operating system or
   the library (`references/crypto-and-randomness.md`).
7. **Errors and logging** (section 7): failures reported without internals; no personal data or
   bodies logged.
8. **Build, dependencies and the artefact** (section 8): a hardening flag removed or weakened is a
   finding; a missing one is a proposal, never a change made here (`.claude/rules/cpp/security.md`,
   "Hardening and analysis"); new dependencies pinned and checked
   (`references/supply-chain.md`, `references/compiler-linker-hardening.md`).
9. **On a hot path** (section 10 and the skill's section 4): a check removed or skipped "for speed"
   without a measurement and a proof is a finding (`.claude/rules/cpp/performance.md`). The answer to a
   measured cost is to make the check provable or move it to the boundary, not to delete it.

Read surrounding code when a finding depends on it: who calls this function, and with what.

Optional, read-only tool help when the repo has a `compile_commands.json`: `clang-tidy -p
<build-dir> <files>` with the repo's configuration, or with the checks `.claude/rules/cpp/security.md`
names, for example
`clang-tidy -p <build-dir> --checks='-*,bugprone-*,cert-*,clang-analyzer-security.insecureAPI.strcpy,clang-analyzer-security.insecureAPI.gets' <files>`.
A clean run narrows where to look; it proves nothing. Fuzzing and the Clang analyzer's security
checkers are set up as `references/fuzzing-and-static-analysis.md` describes; propose them, do not
install them.

## 4. Large scope in parallel

Up to about 15 files: review yourself. Larger: split by trust boundary or by directory and launch
one `cpp-security-auditor` agent per part, all in one message. Give each: its files and the diff text
for them (agents run no git), the boundaries you mapped, the release flags, and "read-only, no git,
never print a secret's value".

## 5. Severity and verification

The scale of `.claude/skills/code-reviewer-cpp/SKILL.md`, as the checklist applies it:

| Priority | Meaning |
|---|---|
| **P0** | A memory-safety or security defect on a path that input can reach: overflow, use after free, injection, a format string from input, a secret in the repo (it must be rotated), verification switched off |
| **P1** | The same defect on a path nothing reaches yet; a hardening flag removed; an unpinned or unchecked new dependency; a check removed from a hot path without a measurement |
| **P2** | Defence in depth missing where the risk is bounded; a proposal for a hardening flag the repo lacks |
| **P3** | Hygiene with no direct risk |

Re-check every P0 and P1 yourself: name the input that triggers it and the path it takes. Drop what
you cannot show.

## 6. Report

```markdown
## C++ security review: <scope> (<n> files, C++<NN>, <service | library | tool>)
Trust boundaries: <list with file:line>

| # | P | Finding | Location |
|---|---|---|---|

### 1. [P0] <title>
`path/to/file.cpp:123` · <rule section, e.g. "Memory safety at trust boundaries">
**Risk:** <what an attacker or a malformed input does, and what it gains>
**Fix:** <the change>
**Prove it:** <a unit test of the failure path under ASan and UBSan, a fuzz target, a readelf check of the binary>

### Not checked
<what the review could not see: the shipped binary, the deployment, callers outside the scope, dependency versions in use>

**Verdict:** block (a P0) | fix before merge (a P1) | OK
```

This review is advisory and does not replace the team's own security review. Change no code; add
no line to `.claude/progress.log`. Offer the fixes as separate work, each security fix in its own
small change.
