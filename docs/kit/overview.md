# The kit: an overview

**Who this is for:** an engineer who is about to use the kit in a C++ or Rust repository, or who
wants to understand what it changes about how a coding agent behaves there.

This page explains what the kit is, what each of its parts does, how the parts fit together, and
how one kit serves two languages. After reading it you can predict what an agent will and will not
do in a repository that has the kit, and you know which file to open to change that.

## The problem the kit solves

A coding agent in a repository starts with general knowledge and no rules. Left alone it will, at
some point: run `git push --force` because a push was rejected; delete a directory that was not
build output; state a C++ or Rust fact from memory that is wrong for the standard the repository
uses; format a whole file and bury a three-line change; or report "tests pass" after a run in which
no test ran.

The kit puts four things in the repository to prevent that:

1. **Rules** the agent reads: what is never done without the user, and how good C++ or Rust is
   written here.
2. **Hooks** that run by themselves and stop the dangerous commands even if a rule was forgotten.
3. **Skills** that hold verified knowledge, so the agent looks a fact up instead of recalling it.
4. **Commands and agents** that turn a task ("review this", "find this crash") into a fixed
   procedure with a defined result.

## Terms

| Term | Meaning here |
|---|---|
| Coding agent | A program that reads and changes a repository on instruction: Claude Code, Codex, GitHub Copilot, Cursor. The kit is built for Claude Code and readable by the others. |
| Rule | A Markdown file Claude Code loads into the agent's context by itself. Short, imperative. |
| Skill | A folder of Markdown the agent opens when a task needs it. Long, detailed, verified. |
| Slash command | A procedure the user starts by typing `/name` in Claude Code. |
| Agent (subagent) | A helper with its own empty context that a command starts for one job and that reports back. |
| Hook | A shell script Claude Code runs at a fixed moment, without the agent choosing to. |
| Guard | A hook that can stop a tool call. |
| Foundation file | `BRAINIAC.md` and the language files beside it: the rules in full, with reasons. |

## What is in the kit

Everything is under `kit/.claude/`, laid out exactly as it lands in a repository's `.claude/`.

| Part | Where | Count | Loaded |
|---|---|---|---|
| Foundation files | `brainiac/BRAINIAC.md`, `brainiac/cpp.md`, `brainiac/rust.md` | 3 | Imported by the repository's `CLAUDE.md` |
| Rules | `rules/`, `rules/cpp/`, `rules/rust/` | 17 rules | By Claude Code: the shared ones always, a language's when a file of that language is touched |
| Skills | `skills/<name>/` | 35 skills | On demand, by description |
| Slash commands | `commands/` | 22 slash commands | When the user types them |
| Agents | `agents/` | 18 agents | When a command starts them |
| Hooks | `hooks/` | 7 hooks | By Claude Code, at tool calls and session start |
| Decision records | `knowledge/decisions/` | 1 | When someone asks why |
| Lessons learned | `fixes/` | empty index | When a task matches an entry |

### The foundation files

`BRAINIAC.md` holds what is true in every repository:

- **Git: never without explicit authorization.** No git command, not even `git status`, unless the
  user asked for it or approved it in the conversation.
- **No Claude API or Console billing.** Work stays inside the interactive session the user started.
- **Nothing leaves the repo, nothing on the machine changes.** No publishing, uploading or
  installing outside the repository; no deleting of a cache other projects share.
- How to write comments, how to work in a repository that already has conventions (they win), and
  "know before you claim": confirm a fact with the toolchain or a reference before stating it.
- The progress log: after a task that changed files, one line in `.claude/progress.log`.

`cpp.md` and `rust.md` each add five foundations for the language and the exact commands that
verify a change:

| | C++ (`cpp.md`) | Rust (`rust.md`) |
|---|---|---|
| 1 | Ownership and lifetime are explicit; no undefined behaviour | Safe Rust first; `unsafe` is a reviewed exception |
| 2 | Errors follow one strategy, and none is ignored | Expected failures are values, not panics |
| 3 | Secrets stay out of the repo and out of the logs | Secrets stay out of the repo and out of the logs |
| 4 | Small, verified steps | Small, verified steps |
| 5 | The build, the standard and the dependencies are explicit | Dependencies and toolchain are explicit |

### The rules

Four rules apply everywhere: `00-brainiac.md` (which rule wins when two disagree), `agents.md`
(when to use a subagent, which model for which job), `git-workflow.md` (how to commit *after* the
user authorized it) and `hooks.md` (what to do when a guard blocks).

The language rules cover coding style, error handling, testing, performance, hot paths and
security, plus `cpp-standard.md` for C++ (which standard the repository builds with and what that
allows): 7 rules for C++ and 6 rules for Rust. Each starts with a `paths:` header:

```yaml
---
paths:
  - "**/*.rs"
  - "**/Cargo.toml"
---
```

Claude Code loads such a rule only when the agent works on a file that matches. That is how one kit
serves both languages without a Rust repository paying context for C++ rules.

### The order of precedence

When two sources disagree, `00-brainiac.md` settles it:

1. The safety rules of `BRAINIAC.md` always apply. Only the user can waive one.
2. The repository's own rules come next: its `AGENTS.md` and the conventions its code already
   follows (error strategy, layout, naming, formatter, test framework).
3. Then the rest of `BRAINIAC.md` and the language file.
4. Then the rules and the skills' defaults, for new code where nothing above decides.

The kit never replaces a repository's conventions as a side effect. A skill teaches; it does not
authorize: a skill that shows `cargo publish` is describing it, not telling the agent to run it.

### The skills

35 skills: 23 for C++ and 12 for Rust, from everyday idioms to lock-free queues and kernel tuning.
Each fact in them was checked against a primary source and each example compiled. The list, with
what each covers, is the [skill catalog](skills.md).

### The slash commands and the agents

There are 11 slash commands per language, with the same eleven jobs:

| Command (`/cpp-…` and `/rust-…`) | What it does | Changes files |
|---|---|---|
| `review` | Reviews a change: findings P0 to P3 with file and line, then a verdict | No |
| `security-review` | The same for security, against the security rule and skill | No |
| `validate` | The quality gate: build, tests (an empty run fails), format, lint, sanitizers on request | No |
| `hot-path-audit` | Reports what costs time on a hot path and the command that would prove it | No |
| `design` | Writes a design note for a low-latency component | Only the note |
| `fix-build` | Lists every error and warning by root cause with a proposed fix; fixes what you choose | Yes |
| `debug` | Crash, hang, undefined behaviour or race: reproduce, find the cause, add the test, fix | Yes |
| `feature` | Implements a feature within the repository's conventions | Yes |
| `refactor` | Changes structure without changing behaviour, pinned by tests first | Yes |
| `optimize` | Changes a hot path to meet a stated target, with before and after numbers | Yes |
| `benchmark` | Writes or fixes a benchmark so that it measures what it claims | Yes |

Each command is a file in `commands/` that states its rules, its steps and the shape of its
result. A command starts an agent when part of the job is large and independent. There are 9 agents
per language: `architect`, `code-reviewer`, `security-auditor` and `performance-analyst` (read-only:
they cannot edit files), and `build-fixer`, `concurrency-specialist`, `debugger`,
`low-latency-optimizer` and `test-engineer`. An agent's file names the skills it loads and the
model tier it runs on.

A command name carries its language (`/cpp-review`, `/rust-review`) so that a repository with both
languages can have both, and so that neither collides with a command built into Claude Code.

### The hooks

Three guards and four helpers. The guards stop destructive commands, paid model usage and edits to
secrets and lockfiles. The helpers format an edited file (only if it was formatted before), flag a
test run that ran nothing, and restate the rules after a long conversation is compacted. What each
blocks and allows, with real examples, is in [`kit/.claude/hooks/README.md`](../../kit/.claude/hooks/README.md);
how they are built and tested is in [hooks.md](hooks.md).

## How the parts work together: one request

Suppose the user types `/rust-review --git` in a repository that has the kit.

1. Claude Code already loaded `CLAUDE.md`, which imports `AGENTS.md`, `BRAINIAC.md` and `rust.md`,
   and the four shared rules.
2. The command file tells the agent its limits for this run: read-only, and `--git` authorizes six
   named read-only git commands and nothing else.
3. The agent runs `git diff`. The Bash guard reads the command, finds nothing destructive, and lets
   it through; Claude Code's permission rule still asks the user to approve it.
4. The agent opens a changed `.rs` file. Claude Code loads the 6 rules for Rust, because the file
   matches their `paths:`.
5. For a large change the command starts `rust-code-reviewer` agents, one per area. Each loads the
   `rust-code-review` skill and returns findings.
6. A finding about an atomic ordering cites the `rust-lock-free-concurrency` skill, where the claim
   can be checked, instead of the agent's memory.
7. The result is the list of findings and a verdict. No file changed, so no line is added to the
   progress log.

## One kit, two languages

Three mechanisms keep the languages apart inside one tree:

| Mechanism | What it separates |
|---|---|
| `paths:` headers on the rules | Which rules are in the agent's context |
| Names (`cpp-…`, `rust-…`) on commands, agents and skills | Which procedures and knowledge are offered |
| Language detection in the hooks (`hooks/lib/repo-lang.sh`) | What the Bash guard treats as build output |

What a guard **blocks** is the same in every repository. What it **allows** depends on the
repository: `rm -rf build` is routine in a C++ repository and suspicious in a Rust one. The file
`kit/manifest.json` records, for every file of the kit, whether it is shared (`core`), C++ or Rust;
the installer reads it to copy one language or both.

## Two ways to put the kit in a repository

| | Copied into the repository | Installed as a plugin |
|---|---|---|
| How | `brainiac init` in the repository (or `bash eng/install-kit.sh --project DIR --lang cpp\|rust\|both` without the CLI) | `claude plugin install brainiac@brainiac` |
| What the repository gets | Everything: foundation files, rules, skills, commands, agents, hooks, `AGENTS.md` section | Skills, commands, agents and hooks |
| Works for | Claude Code, Codex, Copilot, Cursor | Claude Code only |
| Rules loaded by Claude Code | Yes | No: a plugin cannot ship rules, so a hook states the essentials at session start |
| Command names | `/cpp-review` | `/brainiac:cpp-review` |
| Travels with the repository | Yes, once committed | No: each person installs it |

Copying is the full install. The plugin is the quick way to try the kit or to have it in every
repository you open. Both can be active at once. The steps are in the
[guide](../guides/use-the-kit.md); what a plugin can and cannot carry is in [plugin.md](plugin.md).

## What the kit does not do

- It does not make the agent's output correct. It removes classes of mistakes and gives the agent
  verified material; review still matters.
- The hooks are not a sandbox. A command hidden from the parser (`eval`, an encoded script) is not
  blocked; the written rules cover that case. See the limits in the hooks guide.
- It installs no compiler, formatter or linter. The format hook does nothing when `clang-format` or
  `rustfmt` is missing.
- It does not run the Brainiac engine. The kit and the engine are separate parts today; connecting
  them is planned (see the [roadmap](../roadmap.md)).

## What can go wrong

| What you see | Cause | What to do |
|---|---|---|
| The agent runs git without asking | The kit's `settings.json` was not merged into the repository's own | Merge the `permissions` and `hooks` entries; the installer says so when it keeps your file |
| `BLOCKED: rm -rf detected in a project directory` on a build directory | The repository's language was not detected, or the directory has another name | Add the root marker (`CMakeLists.txt`, `Cargo.toml`) or state the languages in `.claude/brainiac/kit.lock.json`; otherwise delete it yourself |
| The C++ rules are missing in a C++ session | No C++ file was touched yet, or the kit is loaded as a plugin | Open a source file; in plugin mode the essentials come from the session hook |
| A hook does nothing on Windows | The hooks need `bash` | Install Git Bash |
| The format hook does nothing | The formatter is not installed, or the file was not formatted before the edit | Install it; an unformatted file is left alone on purpose |

**Read next:** [use the kit in a repository](../guides/use-the-kit.md), then the
[skill catalog](skills.md) and the [hooks guide](../../kit/.claude/hooks/README.md).
