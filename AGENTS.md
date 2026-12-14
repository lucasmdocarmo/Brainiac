# AGENTS.md

Instructions for anyone, human or coding agent, who changes this repository. Claude Code loads
this file through `CLAUDE.md`; Codex, Copilot and Cursor read it directly.

Brainiac is an engineering harness for C++ and Rust work. It has two parts that live in one
repository and are released under one version number:

- **The engine** (`src/`, `schemas/`, `tests/`, `examples/`): a Rust command-line program,
  `brainiac`, that runs an engineering task on a repository under control and keeps evidence of
  what happened.
- **The kit** (`kit/`): rules, skills, slash commands, agents and hooks that make a coding agent
  (Claude Code first) work safely and well in a C++ or Rust repository.

This file is for people who work **on** Brainiac. The rules for repositories that **use** the kit
are in `kit/.claude/brainiac/BRAINIAC.md`. If you are new, read [README.md](README.md) first.

## Three rules that come before everything else

1. **No git command without the user's explicit authorization** for that specific action, not even
   a read-only one. Never commit, push, branch or open a pull request as a side effect of a task.
2. **No paid model usage.** No Anthropic API key, no call to a model API, no `claude -p`, and never
   `brainiac provider live` or `brainiac provider smoke`: those two call a provider on the
   operator's account, and only the operator runs them.
3. **Nothing leaves the repository and nothing on the machine changes.** No publishing, no
   installing, no deleting of a cache other projects share. Credentials stay outside workspaces and
   outside anything a model reads; do not open `~/.brainiac-host/`.

A hook that blocks a command is a question for the user. Do not reword the command to get past it.

## The gate

```bash
make check
```

It must pass before a change is called done. It runs two halves you can also run alone:

| Command | What it runs | Needs |
|---|---|---|
| `make check-engine` | `cargo fmt --check`, Clippy with warnings denied, a locked offline build, the tests, and the storage crash probe | The Rust toolchain pinned in `rust-toolchain.toml`; macOS for the sandbox tests |
| `make check-kit` | The kit structure check, the hook tests, the installer tests, the documentation check, and the generated files' staleness checks | `bash`, the standard tools and `python3` |

`make check` passing is what "it works" means here. Say plainly when you could not run it, and why.

## Layout

```text
Cargo.toml  Cargo.lock  rust-toolchain.toml   the engine's crate; the version here is the product's version
Makefile                                      the gate
src/                                          the engine (library brainiac_core, binary brainiac)
  help.rs  kit.rs                             the daily commands: help, init, skills, skill show, doctor
build.rs                                      embeds kit/ in the binary, so `brainiac init` needs no checkout
schemas/                                      JSON schemas of every document the engine reads or writes
tests/                                        the engine's integration tests and their fixtures
examples/                                     input files for the commands, used by tests and by the docs
templates/                                    blank forms: decision record, task record, review report, ...
planning/tasks.json                           the backlog: the single source of truth for what is done
planning/*.md                                 views generated from tasks.json
planning/records/                             evidence written when a task was closed (never rewritten)
kit/.claude/                                  the kit, exactly as it lands in a repository's .claude/
  brainiac/BRAINIAC.md, cpp.md, rust.md       the rules: shared, then one file per language
  rules/  rules/cpp/  rules/rust/             rules Claude Code loads: 4 shared, 7 C++, 6 Rust
  skills/                                     35 skills (23 C++, 12 Rust), one folder each
  commands/  agents/                          22 slash commands and 18 agents, half per language
  hooks/                                      7 hooks and their helpers; README.md explains them
  settings.json  hooks/hooks.json             hook wiring: copied install, plugin install
  .claude-plugin/plugin.json                  the plugin manifest (the plugin root is kit/.claude)
kit/templates/                                AGENTS.md and CLAUDE.md templates for a repository
kit/repo/                                     pointer files for Copilot and Cursor
kit/manifest.json                             every kit file with its owner (core, cpp, rust); generated
.claude-plugin/marketplace.json               lets Claude Code install the kit as a plugin from this repo
eng/                                          maintenance scripts (checks, tests, generators, installer)
docs/                                         the documentation; docs/reviews/ holds review records
.github/workflows/check.yml                   CI: the gate on macOS, the kit half on Linux
```

## Changing the engine

Read [docs/engine/engineering-standards.md](docs/engine/engineering-standards.md) before the
first change. The short form:

- **A change does not alter a schema, a command's output, an exit code or tested behaviour** unless
  that is the task. Those are contracts other programs rely on.
- **Tests first.** Write the test, watch it fail for the right reason, then write the code.
- **Models propose; only the policy-checked executor acts.** No `eval`, no shell string built from
  model text, no fallback to a weaker isolation when the sandbox is missing.
- **Persist intent before an effect and the result after it.** An unknown outcome is reconciled,
  never relabelled as success and never blindly retried.
- **Evidence is bound to exact inputs** (source, configuration, toolchain). A later change makes it
  stale; it is not edited to fit.
- **The backlog is `planning/tasks.json`.** A task is `verified` only when its acceptance checks
  ran and a record in `planning/records/` says so. After editing the JSON run
  `python3 -I eng/gen-planning-views.py`. See [planning/README.md](planning/README.md).
- **A design decision gets a record** in [docs/decisions.md](docs/decisions.md).

## Changing the kit

Read [docs/kit/authoring.md](docs/kit/authoring.md) before the first change. The short form:

- **Every C++ or Rust fact is verified before it is written**: against the language reference, the
  standard library documentation or the tool's own manual, with the version it holds for. Every
  example is compiled. What could not be confirmed is left out or marked unverified.
- **A hook change starts with two test cases** in `eng/test-hooks.sh`: a command it must block and
  a similar one it must allow. A guard matches command words, never text
  (`kit/.claude/knowledge/decisions/007-command-word-guard.md`).
- **A safety rule may be made more precise, never more permissive**, without the maintainer's
  agreement.
- **Books and other copyrighted sources are read, never copied.** Content adapted from another
  project keeps its notice in `THIRD-PARTY-NOTICES.md`.
- **The kit is embedded in the binary.** `brainiac init` installs the kit that was in `kit/` when
  the binary was built; after a kit change, build (or `cargo install`) again. `tests/daily_cli.rs`
  keeps `brainiac init` and `eng/install-kit.sh` producing the same tree.
- **Generated files are regenerated, not edited**: `kit/manifest.json`
  (`bash eng/gen-manifest.sh`) and `docs/kit/skills.md` (`bash eng/gen-skill-catalog.sh`).
- **Plain language.** Rules and skills are read by people too: short sentences, the reason next to
  the rule.

## Changing the documentation

Every document is written for a capable reader who has never seen the project: it says who it is
for, defines a term before using it, shows a worked example whose output was really produced, says
what is not built, and ends with what to read next. `bash eng/check-docs.sh` checks links, command
names, kit counts and that frame. Records (`docs/reviews/`, `planning/records/`) are never
rewritten; add a dated line instead.

## Releasing a version

The version lives in three files that must agree: `Cargo.toml` (and the matching entry in
`Cargo.lock`), `kit/.claude/.claude-plugin/plugin.json`, and `kit/manifest.json` (regenerated).
`eng/check-kit.sh` fails when they differ. Add the entry to [CHANGELOG.md](CHANGELOG.md).
Publishing a release is the user's action.

## Where to read more

| You want to | Read |
|---|---|
| Understand the whole product | [README.md](README.md), then [docs/architecture.md](docs/architecture.md) |
| Use the kit in a repository | [docs/guides/use-the-kit.md](docs/guides/use-the-kit.md) |
| Run the engine | [docs/guides/run-the-offline-loop.md](docs/guides/run-the-offline-loop.md) |
| Maintain this repository | [docs/guides/maintain.md](docs/guides/maintain.md) |
| Know what is built and what is next | [docs/roadmap.md](docs/roadmap.md) |
