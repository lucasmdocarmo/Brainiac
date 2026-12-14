# How the hooks are built and tested

**Who this is for:** a maintainer who is about to change a hook, add a rule to a guard, or
understand a failing hook test. If you only want to know what the hooks do, read
[`kit/.claude/hooks/README.md`](../../kit/.claude/hooks/README.md) instead; this page assumes it.

This page explains how Claude Code talks to a hook, how the kit's seven hooks share their helper
code, how the Bash guard reaches a decision, and how to add a rule with tests in both directions.

## How Claude Code talks to a hook

Claude Code starts the hook's command and writes one JSON object to its standard input. The hook
answers through its exit status and its output.

Input for a tool call (the fields the kit reads):

```json
{
  "hook_event_name": "PreToolUse",
  "tool_name": "Bash",
  "tool_input": { "command": "rm -rf build" }
}
```

Edit and Write carry `tool_input.file_path` instead of `command`. A `PostToolUse` call also carries
the tool's output. A `SessionStart` call carries a top-level `source`: `startup`, `resume`, `clear`
or `compact`.

Answers the kit uses:

| The hook wants to | It does this |
|---|---|
| Allow | Exit 0 and print nothing |
| Block (guards only) | Print the reason on standard error and exit 2. Claude Code cancels the call and shows the reason to the agent |
| Ask the user | Exit 0 and print `{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"ask","permissionDecisionReason":"…"}}` |
| Add a note for the agent | Exit 0 and print `{"hookSpecificOutput":{"hookEventName":"PostToolUse","additionalContext":"…"}}` (or `SessionStart`) |

Two environment variables matter: `CLAUDE_PROJECT_DIR` is the project's root for every hook;
`CLAUDE_PLUGIN_ROOT` is set for a plugin's hooks and is used only in `hooks.json` to locate the
scripts.

## The files

```text
kit/.claude/hooks/
  pre-bash-guard.sh              guard: destructive and outward-reaching commands
  claude-billing-guard.sh        guard: paid model usage
  protect-sensitive-files.sh     guard: secrets, keys, lockfiles, .git/
  pre-edit-format-snapshot.sh    helper: is the file formatted before the edit?
  post-edit-format.sh            helper: format it after the edit, if it was
  post-test-summary.sh           helper: empty or failed test runs
  session-context.sh             helper: the rules, restated
  hooks.json                     wiring for a plugin install
  lib/hook-input.sh              read a field from the JSON; write a JSON string
  lib/repo-lang.sh               which languages the repository uses
  lib/kit-mode.sh                copied or plugin; should this copy stand down?
  lib/format-state.sh            where the pre-edit state of a file is kept
  lib/crate-edition.sh           the Rust edition of the crate a file belongs to
kit/.claude/settings.json        wiring for a copied install
```

Every hook starts by sourcing what it needs from `lib/`, relative to its own location, so the same
files work from a repository's `.claude/hooks/` and from a plugin's folder.

### `lib/hook-input.sh`: reading the JSON with or without `jq`

`hook_field "$INPUT" command` returns `.tool_input.command`. It uses `jq` when `jq` is installed
and a `sed` extraction otherwise, because `jq` is absent on many machines (Git Bash on Windows, a
fresh macOS).

The `sed` program is written as an extended regular expression (`sed -E`). The basic-expression
form with `\|` is accepted by GNU sed only; on macOS it matches nothing, the guard then sees an
empty command, and an empty command is allowed. A guard that silently allows everything is the
worst failure a guard can have, so the test suite runs every guard case a second time with `jq`
removed from `PATH` (section N).

### `lib/repo-lang.sh`: which language is this repository?

`repo_langs` prints `cpp`, `rust`, both or nothing. It reads `.claude/brainiac/kit.lock.json` when
that file lists `"languages"` (the installer writes it), and otherwise looks for marker files at
the repository's root: `CMakeLists.txt`, `CMakePresets.json`, `meson.build`, `conanfile.txt`,
`conanfile.py` or `vcpkg.json` for C++; `Cargo.toml` for Rust.

Only the root is looked at. When nothing is found the guards allow nothing extra, which is the
safe direction.

### `lib/kit-mode.sh`: copied, plugin, or both

`kit_mode "$0"` prints `copied` when the running script is the project's own
`.claude/hooks/<name>` and `plugin` otherwise. `stands_down "$0"` is true when this copy is a
plugin copy and the project has its own copy of the same hook. Helpers call it first:

```bash
source "$(dirname "$0")/lib/kit-mode.sh"
stands_down "$0" && exit 0
```

Guards never call it. See [plugin.md](plugin.md) for why.

## How the Bash guard decides

The guard is the largest hook, because deciding from a shell command string is hard to do without
blocking harmless commands. Its method, in order:

1. **Extract the command** from the JSON.
2. **Drop heredoc bodies.** In `python3 - <<'PY' … PY` the body is data for `python3`, not shell.
3. **Split it into simple commands** at `;`, `&&`, `||`, `|`, `&` and newlines, respecting quotes
   (`tokenize`).
4. **Take the command word** of each simple command (`check_segment`): skip leading `VAR=value`
   assignments and the prefixes that run another program (`sudo`, `doas`, `env`, `command`,
   `exec`, `nohup`), then remove a leading path (`/usr/bin/git` is `git`).
5. **Look inside what carries a command**: the string after `-c` for `sh`, `bash`, `zsh`, `dash`,
   `ksh` and `busybox` (also in a cluster such as `-lc`), the bodies of `$(…)` and backticks, and
   the command that `xargs`, `timeout` and `find -exec` run. The inner command goes through the
   same steps, to a depth of 4.
6. **Dispatch on the command word** to a checker: `check_git`, `check_rm`, `check_cmake`,
   `check_build_tool`, `check_ccache`, `check_conan`, `check_vcpkg`, `check_cargo`,
   `check_rustup`, `check_kill`. A checker looks at that command's own arguments.
7. **The first checker that objects** prints `BLOCKED: …` and the guard exits 2. If none objects,
   the guard exits 0 (or prints the "ask" answer for git in plugin mode).

Because the decision starts from command words, text that merely mentions a dangerous command is
never a reason to block:

| Command | Decision | Why |
|---|---|---|
| `git push --force` | Block | Command word `git`, arguments `push --force` |
| `echo "never run git push --force"` | Allow | Command word `echo` |
| `grep -rn 'rm -rf' docs/` | Allow | Command word `grep` |
| `bash -c 'git reset --hard'` | Block | Unwrapped: command word `git` |
| `find . -name '*.o' \| xargs rm -rf` | Block | The guard cannot see what `xargs` will pass to `rm` |
| `cd crates/app && cargo publish` | Block | Second simple command: `cargo publish` |
| `cargo publish --dry-run` | Allow | The checker knows the dry run uploads nothing |

The alternatives that were tried and rejected (matching the whole string with regular expressions;
a real shell parser) and the measurements behind the choice are in the decision record
[`007-command-word-guard.md`](../../kit/.claude/knowledge/decisions/007-command-word-guard.md).

### The one place the repository matters

`check_rm` blocks a recursive force-delete unless every target is on the build-output allowlist.
The allowlist is assembled per run from `repo_langs`: the C++ names in a C++ repository, `target`
in a Rust repository, both in a repository with both, and in every repository `node_modules` and
paths under `/tmp`. A package cache (`~/.cargo`, `~/.conan2`, …) is checked first and is never
allowed, whatever its last path component is.

## The test suite

`eng/test-hooks.sh` sends each hook the JSON Claude Code would send and checks the exit status and
the output. It needs no network, no Claude and no compiler.

```console
$ bash eng/test-hooks.sh
   -   skipped, clang-format is not installed: the options the format hooks pass to clang-format
   hook check: 941 cases OK, 1 skipped (clang-format not installed)
```

A *context* is a throwaway directory the hooks see as the project: `cpp` (has `CMakeLists.txt`),
`rust` (has `Cargo.toml`), `mixed` (both) and `none` (neither).

| Section | What it covers |
|---|---|
| K | `lib/repo-lang.sh` and `lib/kit-mode.sh` |
| A | Bash guard: git, `rm`, processes. Run in all four contexts, because these answers must not depend on the repository |
| B, C | Bash guard: C++ tools; Rust tools. Each run in its own context and in `mixed` |
| D | Bash guard: what a repository's language allows |
| E, F | Billing guard; file protection |
| N | A to F again with `jq` missing from `PATH` |
| G, H | Format hooks (with stand-in formatters, so no compiler is needed); test summary |
| I | Session context |
| J | Plugin and copied kit at once: helpers stand down, guards still block, git is asked about |
| R | The real `rustfmt`, `clang-format` and `jq` accept the options the hooks pass. A missing tool is a counted skip, never a silent pass |

Run part of it while you work:

```console
$ ONLY=D bash eng/test-hooks.sh
   hook check: 25 cases OK
```

`HOOKS=/path/to/hooks bash eng/test-hooks.sh` tests another copy of the hooks, for example the ones
installed in a repository.

## Adding a rule to the Bash guard

Suppose `conan remove '*'` should be blocked (it empties the local package cache) while
`conan remove mylib/1.0` stays allowed.

1. **Write both cases first**, in the section for that tool (B for C++ tools):

   ```bash
   bash_guard block "conan remove '*'"
   bash_guard block "conan remove '*' -c"
   bash_guard allow 'conan remove mylib/1.0'
   bash_guard allow 'echo conan remove "*"'
   ```

   `bash_guard block CMD` passes when the guard exits 2 on `CMD`; `bash_guard allow CMD` passes
   when it exits 0.
2. **Run the section and watch the `block` cases fail**: `ONLY=B bash eng/test-hooks.sh`. A new
   `block` case that passes before the rule exists is testing something else.
3. **Add the check** to the tool's checker in `pre-bash-guard.sh`. Match on the arguments of that
   one command; never search the whole command string.
4. **Run the whole suite**: `bash eng/test-hooks.sh`. Section N proves the rule also holds without
   `jq`.
5. **Document it**: the table in `kit/.claude/hooks/README.md`, and the rule table in the decision
   record if the rule reaches past the project.

The same order applies to the other hooks: the helpers `billing`, `protect` and `check` do for them
what `bash_guard` does for the guard.

## Rules for hook code

- A guard may be made more precise, never more permissive, without the maintainer's agreement.
- A helper never blocks: every path exits 0, even when its formatter is missing or its input is
  not what it expected.
- No hook runs git. Git needs the user's authorization and a hook runs unasked.
- No hook writes inside the repository. The format state lives in a private directory under
  `$TMPDIR`.
- Hooks run on macOS (BSD tools, bash 3.2) and Linux (GNU tools): no GNU-only `sed` or `grep`
  options, no bash 4 features. CI runs the suite on both.

## What can go wrong

| What you see | Likely cause |
|---|---|
| A new `block` case passes before you wrote the rule | Another rule already blocks it, or the case is in a context where it is blocked for a different reason. Read the `BLOCKED:` message |
| A case fails only in section N | The rule depends on something `jq` decoded (an escape, a newline) that the `sed` fallback leaves encoded |
| A case fails only on Linux, or only on macOS | A GNU-only or BSD-only option of `sed`, `grep`, `awk` or `stat` |
| Section J fails after you added a helper | The helper does not start with `stands_down "$0" && exit 0` |
| `kit check` fails after you added a hook file | Regenerate the manifest (`bash eng/gen-manifest.sh`) and wire the hook in both `settings.json` and `hooks.json` |

**Read next:** the [decision record](../../kit/.claude/knowledge/decisions/007-command-word-guard.md)
for the guard's design, and [maintaining the repository](../guides/maintain.md) for the full gate.
