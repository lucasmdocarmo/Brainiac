---
description: >
  BRAINIAC precedence rule. Loaded first; settles conflicts between the kit's rules and
  skills, the repo's own rules and the BRAINIAC foundations.
---

# BRAINIAC precedence

This rule and the three beside it (`agents.md`, `git-workflow.md`, `hooks.md`) apply in every repo.
The rules in `cpp/` and `rust/` load only when you work on a file of that language.

**Git: no git command of any kind (read-only included) without the user's explicit authorization in
this conversation.** This overrides every rule and skill here that tells you to commit, branch, stash,
push or "make atomic commits" (`git-workflow.md`, workflow and review skills). See "Git: never without
explicit authorization" in `.claude/brainiac/BRAINIAC.md`.

**No Claude API or Claude Console billing.** Never use an Anthropic API key, call the Claude API or start
headless Claude runs (`claude -p`, `claude plugin eval`). This overrides every skill or rule that
evaluates, benchmarks or automates with Claude. See `.claude/brainiac/BRAINIAC.md`.

**Nothing leaves the repo without the user.** No publishing or uploading of packages, no installing
outside the repo (system directories, `cargo install`, rustup toolchains, components and targets,
system packages), no deleting of caches or toolchains other projects share. See "Nothing leaves the
repo" in `.claude/brainiac/BRAINIAC.md`, and the tool lists in `.claude/brainiac/cpp.md` and
`.claude/brainiac/rust.md`.

**No paid model usage of any kind.** The Brainiac engine's `brainiac provider live` and
`brainiac provider smoke` call a model provider on the operator's account: the operator runs them,
an agent never does.

The rules in this folder and the skills in `.claude/skills/` come from several sources. When they
disagree, in this order:

1. **BRAINIAC.md's safety rules always apply**: no secrets in config or source, git only with the user's
   authorization, no Claude API billing, nothing published or installed outside the repo, no logged
   secrets or personal data, no destructive commands without asking. Only the user can waive one.
2. **The repo's own rules win next**: `AGENTS.md` (outside its BRAINIAC section) and the code's established
   conventions: its error strategy, its layout, its naming, its formatter and lint configuration, its
   test framework, its branch names and PR format. Don't replace any of them as a side effect.
3. **Then the rest of `.claude/brainiac/BRAINIAC.md` and the language file** (`.claude/brainiac/cpp.md`,
   `.claude/brainiac/rust.md`): the five foundations and the verification commands.
4. **Then these rules and the skills' defaults** apply to new code where nothing above decides.

Specifically:

- **A skill teaches; it does not authorize.** A skill that shows a command (a publish, an install, a
  cache clean, a git command) is describing it, not telling you to run it.
- **Subagents:** a subagent starts with an empty context and can cost as much as a fresh session. Use
  one when a command asks for it, or when the work is large, independent and you only need its
  conclusion; for anything a handful of file reads answers, work directly.
- **Verified facts only:** where a skill and the toolchain disagree, the toolchain is right; report the
  difference so the skill can be corrected. Don't repeat a C++ or Rust fact you could not confirm as if
  it were certain.
- **Hooks:** a guard that blocks a command is a question for the user, never an obstacle to route
  around (`hooks.md`).
