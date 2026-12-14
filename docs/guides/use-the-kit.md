# Use the kit in a repository

**Who this is for:** an engineer with a C++ or Rust repository who wants a coding agent to work in
it under the Brainiac rules. No knowledge of the kit is assumed.

You will install the kit, see what landed in your repository, fill in the two files that describe
your project, and run a first command. There are two ways to install; this guide covers both and
says when to pick which.

## Before you start

| You need | Why |
|---|---|
| The `brainiac` command | It carries the kit and installs it. Build it once from a checkout of the Brainiac repository: `cargo install --path . --locked --offline` |
| `bash` (Git Bash on Windows) | The hooks are shell scripts |
| Claude Code, or Codex, Copilot or Cursor | The kit is instructions for a coding agent |
| Optional: `clang-format` (C++), `rustfmt` (Rust), `jq` | The format hook uses the formatter; the hooks use `jq` when present and work without it |

Nothing is installed on your machine by the kit, and nothing in this guide runs git.

## Pick a way

| | Copy the kit into the repository | Install the Claude Code plugin |
|---|---|---|
| Choose it when | The repository is one you work in regularly, or a team shares it | You want to try the kit, or want it in every repository you open |
| You get | Everything: rules, skills, commands, agents, hooks, and an `AGENTS.md` section | Skills, commands, agents and hooks; the rules are summarised by a hook |
| Other agents (Codex, Copilot, Cursor) | Yes | No |

If unsure, copy. The plugin path is at the end of this guide.

## Copy the kit into the repository

The examples use a C++ repository at `/work/orderbook`. Replace the path with yours, and `cpp` with
`rust` or `both`.

### Step 1: see what would happen

In the repository:

```console
$ cd /work/orderbook
$ brainiac init --dry-run
Brainiac kit 0.5.0 for C++ -> /work/orderbook
   would copy 313 files, 0 are already the same, 0 of yours differ and would be kept
```

`--dry-run` writes nothing. Three things are decided for you, and each can be said explicitly:

| Decided for you | How | Say it yourself |
|---|---|---|
| The project | The current folder | `--project DIR` |
| The language | From the build files in the project's top folder: `Cargo.toml` means Rust; `CMakeLists.txt`, `CMakePresets.json`, `meson.build`, `conanfile.txt`, `conanfile.py` or `vcpkg.json` means C++; both mean both. A kit already installed keeps the languages it recorded | `--lang cpp`, `--lang rust` or `--lang both` |
| The skills | All skills of those languages | `--skill NAME`, once per skill, for only those |

Here the language is C++, so the shared files and the C++ files are selected; the Rust rules,
skills, commands and agents are left out. A project with no build file is refused, and nothing is
written:

```console
$ brainiac init
Refused (language_not_detected): no Cargo.toml or CMake, Meson, Conan or vcpkg file here; name the language: brainiac init --lang cpp|rust|both
```

No `brainiac` command? `bash eng/install-kit.sh --project /work/orderbook --lang cpp [--dry-run]`,
run from a Brainiac checkout, installs the same files. It has no detection: `--project` and
`--lang` are required.

### Step 2: install

```console
$ brainiac init
Brainiac kit 0.5.0 for C++ -> /work/orderbook
   313 copied, 0 already the same, 0 kept
   Next: open the project in Claude Code and type /<skill>. List them: brainiac skills
   Check the install any time: brainiac doctor
```

Running it again changes nothing (`0 copied, 313 already the same, 0 kept`). To check the install
at any time, without changing anything:

```console
$ brainiac doctor
Brainiac kit 0.5.0 for C++ in /work/orderbook
   files: 310 as shipped, 0 changed by you, 0 missing
   hooks: 7 wired in .claude/settings.json
   tools on your PATH:
      found   jq            hooks (they also work without it)
      found   git           hooks and the engine
      found   cmake         C++
      absent  clang-format  C++
      absent  clang-tidy    C++
   healthy
```

`doctor` counts the 310 kit files (the lock file, `AGENTS.md` and `CLAUDE.md` are yours to edit and
are not compared). A file you changed is listed and is not a problem; a missing file or a hook the
settings name that does not exist is, and the exit status is then 3. An absent tool is information:
the format hook does nothing without `clang-format`.

The repository now has:

```text
/work/orderbook/
  .claude/
    brainiac/BRAINIAC.md        the rules for every repository
    brainiac/cpp.md             the C++ rules and verification commands
    brainiac/kit.lock.json      the kit version and languages installed here
    rules/                      rules Claude Code loads by itself
    skills/                     23 skills for C++
    commands/                   11 slash commands: /cpp-review, /cpp-validate, ...
    agents/                     9 agents the commands use
    hooks/                      the guards and helpers
    settings.json               wires the hooks; asks before any git command
  AGENTS.md                     instructions for every coding agent, with a BRAINIAC section
  CLAUDE.md                     what Claude Code reads first; imports AGENTS.md and the rules
  .github/copilot-instructions.md   points Copilot at AGENTS.md
  .cursor/rules/brainiac.mdc        points Cursor at AGENTS.md
```

The lock file is three lines, and the hooks read it to know the repository's language:

```json
{
  "schema": "brainiac-kit-lock/v1",
  "version": "0.5.0",
  "languages": ["cpp"]
}
```

### Step 3: describe your project in `AGENTS.md`

`AGENTS.md` is the one file every agent reads. The installer created it with a placeholder for your
project and a marked section it owns:

```markdown
## Project

<!-- This repo's architecture, conventions, build and test notes, owners. -->

<!-- brainiac:begin: written by Brainiac; a kit upgrade replaces this section, so edit outside it -->
## BRAINIAC

This repo follows **Brainiac** for C++. Its rules are in `.claude/brainiac/BRAINIAC.md` and, for the
language, in `.claude/brainiac/cpp.md`: read them before changing code. ...
<!-- brainiac:end -->
```

Write your project's own rules **outside** the two markers: how the code is laid out, which error
strategy it uses, how to build and test it, what must never change. Your rules win over the kit's
defaults, except the safety rules. A later install replaces only what is between the markers.

### Step 4: fill in `CLAUDE.md`

`CLAUDE.md` was created with hints in angle brackets and comments. Replace them:

```markdown
**Stack:** <the language standard or edition, the build system, the main libraries>

## Commands

cmake --preset <preset>
cmake --build --preset <preset>
ctest --preset <preset> --output-on-failure --no-tests=error
# <how to run the program>
```

The "Code Review Rules" section at the end is read on every review: list the contracts a reviewer
must protect in this repository (a stable public header, a module with no allocation, ...).

### Step 5: start Claude Code and check that the kit is active

Open Claude Code in the repository. Three quick checks:

1. Type `/cpp-` and see the kit's commands offered.
2. Ask the agent to run `git status`. Claude Code asks you to approve it: that is the kit's
   permission rule, and the agent should not have tried without your request in the first place.
3. Ask it to edit `.env`. The edit is refused:

   ```text
   Blocked: '/work/orderbook/.env' is an environment file. Environment files hold secrets; the user edits them manually.
   ```

### Step 6: run a first command

```text
/cpp-validate
```

It configures and builds with warnings as errors, runs the tests (a run with no tests counts as a
failure), checks formatting and lint, and reports each step's result. It changes no file. Then try
`/cpp-review` on a change: findings from P0 (must fix) to P3 (suggestion) with file and line, and a
verdict.

Whether and when to commit the kit's files to your repository is your decision; the kit never runs
git for you.

## If the repository already has files

The installer never replaces a file of yours that differs from the kit's. It keeps yours and says
what to do. The example is the shell installer's output; `brainiac init --lang both` reports the
same counts and, when it keeps your `settings.json`, also writes the kit's settings beside it as
`.claude/settings.brainiac.json` (Claude Code does not read that file) so that you can merge the
two:

```console
$ bash eng/install-kit.sh --project /work/orderbook --lang both
Brainiac kit 0.5.0 for C++ and Rust -> /work/orderbook
   161 copied, 309 already the same, 1 kept
   kept (yours differs from the kit's): .claude/settings.json
   Your .claude/settings.json was kept, so the kit's hooks are not wired yet: merge the
   "permissions" and "hooks" entries of <brainiac>/kit/.claude/settings.json into it.
   replaced the BRAINIAC section of AGENTS.md
   CLAUDE.md is yours and was not changed. Add these lines to it so Claude Code loads the kit:
     @AGENTS.md
     @.claude/brainiac/BRAINIAC.md
     @.claude/brainiac/cpp.md
     @.claude/brainiac/rust.md
```

| Existing file | What the installer does |
|---|---|
| A kit file you changed (a rule, a hook, `settings.json`) | Keeps yours, lists it |
| `AGENTS.md` without the markers | Adds the BRAINIAC section at the end; your text is untouched |
| `AGENTS.md` with the markers | Replaces what is between them |
| `CLAUDE.md` | Keeps it and prints the import lines to add |

Until `settings.json` is merged, the hooks do not run: do that merge before relying on the guards.

## Only some skills, or a skill without installing anything

List what the kit has:

```console
$ brainiac skills --lang cpp
Brainiac kit 0.5.0: 23 skills

C++ (23)
  advanced-cpp-engineering               Senior-level C++ across the whole stack of decisions - system architecture AND line…
  code-reviewer-cpp                      Principal-level C++ code-review and architecture auditor. Use whenever the user han…
  cpp-build-tooling                      Building C++ projects correctly - target-based CMake, CMakePresets.json, dependenci…
…
```

Install the rules, hooks, commands and agents with only the skills you name:

```bash
brainiac init --skill cpp-testing --skill cpp-debugging
```

The lock file then records the chosen skills, and `brainiac doctor` checks exactly those. Running
`brainiac init` later without `--skill` adds the rest.

To use one skill in a chat or with an agent in a project that has no kit, print it:

```console
$ brainiac skill show cpp-testing
---
name: cpp-testing
description: Testing C++ - choosing between GoogleTest/GoogleMock, Catch2 v3 and doctest, …
…
```

That is the skill's `SKILL.md`, unchanged. `brainiac skill show cpp-testing --json` gives a
document (`brainiac-kit-skill/v1`) with the text, the language and the list of the skill's other
files; `brainiac skills --json` gives the whole catalogue (`brainiac-kit-skills/v1`). An agent that
can run a command can therefore find and load a skill by itself.

## Adding the second language later

Run the installer again with `--lang both`, as in the output above. It copies the other language's
files, updates the lock, and rewrites the BRAINIAC section to name both languages. Running the
same command twice changes nothing.

## Using the kit day to day

- **Ask in plain words.** "Add a bounded queue to the feed handler" works; the agent follows the
  rules and reads the skills it needs. Use a slash command when you want a fixed procedure and a
  defined result.
- **When a guard blocks a command**, the agent tells you what was blocked and why and asks how to
  proceed. Run the command yourself if it is what you want. The agent must not reword it.
- **Git is yours.** Tell the agent exactly which git action you authorize ("commit these two files
  with this message"). Authorization for one action is not authorization for the next.
- **Other agents.** Codex, Copilot and Cursor read `AGENTS.md`, which sends them to the rules and
  skills. The hooks and slash commands are Claude Code features and do not run there.
- **The progress log.** After a task that changed files, the agent appends one line to
  `.claude/progress.log`: the date, what changed, how it was verified.

## The commands at a glance

Replace `cpp` with `rust` for a Rust repository.

| You want to | Type | It changes files |
|---|---|---|
| Check that the repository is healthy | `/cpp-validate` | No |
| Have a change reviewed | `/cpp-review` (add `--git` to let it read the diff) | No |
| Have a change reviewed for security | `/cpp-security-review` | No |
| Know what is slow on a hot path | `/cpp-hot-path-audit <path>` | No |
| Get the build working | `/cpp-fix-build` | Yes, what you choose |
| Find the cause of a crash or race | `/cpp-debug` | Yes |
| Implement something | `/cpp-feature` | Yes |
| Restructure without changing behaviour | `/cpp-refactor` | Yes |
| Meet a latency or throughput target | `/cpp-optimize` | Yes |
| Measure correctly | `/cpp-benchmark` | Yes |
| Design a component before coding | `/cpp-design` | Only the design note |

## Install as a Claude Code plugin instead

```bash
claude plugin marketplace add lucasmdocarmo/Brainiac
```

```bash
claude plugin install brainiac@brainiac
```

Or, to try it from a checkout without installing:

```bash
claude --plugin-dir /path/to/Brainiac/kit/.claude
```

In plugin mode the commands are `/brainiac:cpp-review` and so on, the rules are summarised at
session start instead of loaded, and git approval comes from the Bash guard. The details are in
[the plugin page](../kit/plugin.md).

## Removing the kit

Delete what the installer created: `.claude/brainiac/`, the kit's folders under `.claude/`
(`rules`, `skills`, `commands`, `agents`, `hooks`, `knowledge`, `fixes`), the kit's entries in
`.claude/settings.json`, the two pointer files, and the text between the markers in `AGENTS.md`.
There is no uninstall command yet.

## What can go wrong

| What you see | Cause | What to do |
|---|---|---|
| `install-kit: '…' is not a directory` | The project path is wrong | Give an existing directory |
| `install-kit: --lang must be cpp, rust or both` | A misspelt language | Use one of the three |
| `… is the Brainiac repository itself` | `--project` points at the Brainiac checkout | Point it at the repository that will use the kit |
| The slash commands are not offered | Claude Code was started in another folder, or before the install | Restart Claude Code in the repository's root |
| The agent runs git without asking | Your own `settings.json` was kept and not merged | Merge the kit's `permissions` and `hooks` entries |
| `BLOCKED: rm -rf detected in a project directory` on your build folder | The folder's name is not on the build-output list for this language | Delete it yourself, or tell the agent which command you authorize |
| Nothing is formatted after an edit | The formatter is missing, or the file was not formatted before | Install the formatter; unformatted files are left alone on purpose |

**Read next:** [the kit overview](../kit/overview.md) to understand each part, the
[hooks guide](../../kit/.claude/hooks/README.md) for exactly what is blocked, and the
[skill catalog](../kit/skills.md).
