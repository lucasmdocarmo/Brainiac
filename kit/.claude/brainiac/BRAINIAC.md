# BRAINIAC foundations

This repo follows **Brainiac**, a kit of rules, guard hooks, skills, commands and agents for work on
C++ and Rust code. This file holds the rules that are the same in every repo, whatever its language.
The language files hold the rest:

- `.claude/brainiac/cpp.md`: the five foundations and the verification commands for C++;
- `.claude/brainiac/rust.md`: the same for Rust.

Read this file first, then the language file for the code you are about to touch. A repo with both
languages follows both. A project's own `AGENTS.md` adds what is specific to it.

## Git: never without explicit authorization

**Do not run any git command unless the user explicitly asks for it or approves it in this
conversation.** That means every git command, read-only ones included: `status`, `diff`, `log`,
`show`, `blame`, `branch`, `checkout`/`switch`, `add`, `commit`, `stash`, `reset`, `merge`, `rebase`,
`pull`, `fetch`, `push`, `tag`, `init`, `clone`, `remote`, `submodule`. It also covers tools that run git
for you (`gh`, IDE git actions, `cargo new` and `cargo init` without `--vcs none`).

- Authorization is per action and does not carry over: "commit this" is not permission to push,
  and yesterday's "go ahead" is not today's.
- When you need git (to see what changed, to commit, to open a PR), ask for that exact command and say
  why, and carry on with the parts of the task that don't depend on it. If the user declines, work
  without it (read the files instead of `git diff`).
- A kit command the user runs that lists read-only git commands grants those commands, nothing more. A
  command you start on your own, or one another command tells you to follow, grants no git permission:
  read the changed files instead, or ask. Commits, pushes and PRs still need a clear "yes".
- Never commit, push or open a PR as a side effect of another task, and never assume the user wants
  their work committed. Leave the working tree as it is; the user decides what to commit.

Two things back this rule up, depending on how the kit is loaded:

- **Copied into the repo:** `.claude/settings.json` has `Bash(git:*)` and `PowerShell(git *)` ask
  rules. Claude Code asks for approval before any command written as `git ...` in the Bash or
  PowerShell tool, also inside a compound command. The rules match command text, so they are a
  backstop, not a sandbox: `/usr/bin/git` or `bash -c 'git ...'` is not matched.
- **Loaded as a plugin:** a plugin cannot ship permission rules, so the `pre-bash-guard.sh` hook asks
  instead. It reads the command the way a shell would and asks whenever a command word is `git`,
  including `/usr/bin/git` and `bash -c 'git ...'`. It covers the Bash tool only, not PowerShell.

Either way the rule above applies to every git command, matched by a backstop or not.

## Claude API and Claude Console billing: not authorized

Work happens inside the interactive Claude Code session the user started. Billing a Claude API or Claude
Console account is not authorized, so never start paid usage from a command: no Anthropic API keys or
tokens (`ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`), no calls to `api.anthropic.com` or the Console, no
headless or batch Claude runs (`claude -p`, `claude plugin eval`, `claude setup-token`), and no code that
calls the Claude API on the user's behalf. If a task seems to need one of these (bulk evaluations, a CI
job that runs Claude), stop and tell the user instead. The `claude-billing-guard.sh` hook blocks these
commands.

The same holds for any other paid model usage. The Brainiac engine can call a model provider with
the operator's own account (`brainiac provider live`, `brainiac provider smoke`). The operator runs
those commands by hand; an agent never does, and the hook blocks them too. The engine's offline
commands (`brainiac provider schema`, `egress-check`, `wire-replay` and the rest) spend nothing and
are allowed.

## Nothing leaves the repo, nothing on the machine changes: the user's call

Three things are never done as a side effect of a task, in any language:

- **Publishing or uploading** a package, a crate, a recipe or a binary. Other people build from it,
  and most registries never let a version be replaced.
- **Installing outside the repo**, with or without `sudo`: a system prefix, a user-wide tool
  directory, a toolchain, a system package (`apt`, `brew`, `winget`, `choco`).
- **Deleting or emptying a cache that every project on the machine shares.** Deleting this repo's
  own build output is fine.

Each language file lists the exact commands and directories these rules cover for its tools, and
which of them the `pre-bash-guard.sh` hook blocks. The hook is a backstop: it reads Bash commands
only, it does not block `sudo` or system package managers, and the rules apply to what it misses.

What the guard treats as build output depends on the repo. `build`, `build-*`, `cmake-build-*`,
`out` and `.vs` may be deleted without a prompt in a C++ repo, `target` in a Rust repo, and both
sets in a repo with both. In a repo the guard cannot classify, neither is build output: ask.

## Comments and documentation

- **A comment says why, not what:** the reason, the constraint, the trade-off, the ticket or spec.
  Don't write one that restates the code. When the code under a comment changes, fix or delete the
  comment. No commented-out code.
- **Document a public interface with what the signature can't show.** Each language file says what
  that is for its language, with an example.
- This applies to the lines you write or change: don't strip a repo's existing comments as a side effect.

## Working on an existing repo

The repo's own rules come first: its `AGENTS.md`, its toolchain and language version, its formatter
and lint configuration, its error handling, its naming, its layout and its test style decide; the
Brainiac files fill the gaps. Don't reformat files you aren't changing, don't modernise code you
weren't asked to touch, and don't change the build system, the package manager or the language
version as a side effect. A change of that kind is its own task, agreed with the user. The safety
rules above (git, billing, publishing, installing, shared caches) and the rule on secrets in each
language file apply whatever the repo says, unless the user decides otherwise.

## Know before you claim

A confident wrong answer costs more than a lookup. Before stating a fact about a language, its
standard library, a compiler, a build tool or a package, confirm it: compile it with the repo's
toolchain, read the reference or the item's documentation, or check the matching skill in
`.claude/skills/`. Say which language version and which compiler or toolchain an answer assumes when
it matters, and say plainly when something is unverified.

## Progress log

After a task that changed files in the repo, append one line to `.claude/progress.log` (date, what
changed, how it was verified). Read-only work (reviews, assessments, answers) adds no line.
