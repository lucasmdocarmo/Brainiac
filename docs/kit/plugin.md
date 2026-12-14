# The kit as a Claude Code plugin

**Who this is for:** someone who wants the kit in Claude Code without copying files into a
repository, and maintainers who need to know what a plugin can and cannot carry.

This page explains what a Claude Code plugin is, how this repository is set up to be one, how to
install and try it, and the four differences from a copied kit that follow from the plugin format.

## What a plugin is

A *plugin* is a folder that Claude Code loads in addition to a project's own `.claude/` folder. A
plugin can carry **skills, slash commands, agents and hooks**. It cannot carry rules, permission
settings, `settings.json` or `CLAUDE.md`: those belong to a project or a user, never to a plugin.

A *marketplace* is a repository with a file that lists plugins and where each one is. Claude Code
installs a plugin by marketplace name.

This repository is both:

| File | Role |
|---|---|
| `.claude-plugin/marketplace.json` (repository root) | The marketplace, named `brainiac`. It lists one plugin whose source is `./kit/.claude` |
| `kit/.claude/.claude-plugin/plugin.json` | The plugin's manifest: name `brainiac`, version, description |
| `kit/.claude/hooks/hooks.json` | The plugin's hook wiring. It uses `${CLAUDE_PLUGIN_ROOT}`, which Claude Code sets to the plugin's folder |

The plugin root is `kit/.claude`, the same tree that is copied into a repository. Nothing is
duplicated: one tree, two ways to load it.

## Install it

From GitHub, once per machine:

```bash
claude plugin marketplace add lucasmdocarmo/Brainiac
```

```bash
claude plugin install brainiac@brainiac
```

`brainiac@brainiac` reads "the plugin `brainiac` from the marketplace `brainiac`".

To try the kit from a checkout without installing anything, start Claude Code with the folder:

```bash
claude --plugin-dir /path/to/Brainiac/kit/.claude
```

These commands were written from the Claude Code documentation as of December 2026 and are not run
by this repository's checks, because they change the user's Claude Code configuration. If one fails,
`claude plugin --help` shows the current form.

## What changes compared with a copied kit

### 1. Command and agent names carry the plugin's name

| Copied | Plugin |
|---|---|
| `/cpp-review` | `/brainiac:cpp-review` |
| agent `rust-debugger` | agent `brainiac:rust-debugger` |

### 2. The rules are not loaded

A copied kit's rules load from `.claude/rules/`. A plugin cannot ship rules. The plugin's
`session-context.sh` hook closes the gap at session start: it states the safety rules and the
essentials of the repository's language, says where the kit's files are on disk, and tells the
agent to read `BRAINIAC.md` and the language rules before the first change.

This is weaker than loaded rules: the full rule text is in the agent's context only after it reads
the files. For a repository you work in every day, copy the kit.

### 3. Git approval comes from the guard

A copied kit asks before any git command through `permissions.ask` in `settings.json`. A plugin
cannot ship permission rules, so in plugin mode the Bash guard answers "ask" for a command whose
command word is `git`:

```console
$ echo '{"tool_input":{"command":"git status"}}' | bash kit/.claude/hooks/pre-bash-guard.sh
{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"ask","permissionDecisionReason":"Brainiac: git commands need your approval."}}
```

Claude Code then shows the user the command and waits. Destructive git commands are still blocked
outright, in both modes. One limit: a git command run through the PowerShell tool is not asked
about in plugin mode, because the guard parses Bash.

### 4. Paths written as `.claude/<x>` point into the plugin

The kit's files refer to each other as `.claude/skills/...`, `.claude/rules/...`. In a copied kit
those paths exist in the repository. In plugin mode the session hook tells the agent the real
location:

```text
Brainiac kit files: <plugin root>. A path written as .claude/<x> in a Brainiac file is <plugin root>/<x>.
```

## Plugin and copy at the same time

This happens when you installed the plugin and then open a repository that has the kit copied in.
Claude Code runs both copies of every hook, in parallel. The kit handles it:

- The **helpers** (format, test summary, session context) must act once. The plugin's copy of a
  helper checks whether the repository has its own copy of the same hook, and does nothing if so.
- The **guards** always run, in both copies. Two blocks are harmless; a missed block is not.

The check compares the running script's real location with the project's `.claude/hooks/`. It does
not rely on the `CLAUDE_PLUGIN_ROOT` variable, which is documented for plugin hooks only.

## What can go wrong

| What you see | Cause | What to do |
|---|---|---|
| `/cpp-review` is not found | Plugin commands are namespaced | Type `/brainiac:cpp-review` |
| The agent does not seem to know the language rules | Rules do not load from a plugin | Tell it to read the rules, or copy the kit into the repository |
| A file is formatted twice | An old copy of the kit without the stand-down check is in the repository | Reinstall the copy with `eng/install-kit.sh` |
| `plugin install` cannot find the plugin | The marketplace was not added, or the name is wrong | Run the `marketplace add` command first; the name is `brainiac@brainiac` |

## For maintainers

- The version in `plugin.json` must equal the one in `Cargo.toml` and `kit/manifest.json`;
  `eng/check-kit.sh` fails otherwise.
- `eng/check-kit.sh` also checks that the marketplace entry's name equals the manifest's name and
  that every hook named in `hooks.json` exists.
- A hook that acts (formats, injects context) must start with `stands_down "$0" && exit 0`.
  Section J of `eng/test-hooks.sh` tests both modes at once.
- The facts about what a plugin may carry come from Claude Code's documentation and can change
  with a release. Re-read the plugin and hooks pages before changing the wiring.

**Read next:** [use the kit in a repository](../guides/use-the-kit.md) for both install paths step
by step, and [how the hooks are built](hooks.md).
