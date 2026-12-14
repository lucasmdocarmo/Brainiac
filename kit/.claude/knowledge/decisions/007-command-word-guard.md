# ADR-007: The Bash Guard Matches Command Words, Not Command Text

## Status

Accepted

## Context

`hooks/pre-bash-guard.sh` is a PreToolUse hook on the Bash tool. It decides
whether a command is destructive enough to stop, and it had been deciding by
grepping the whole command string:

```bash
if echo "$COMMAND" | grep -qE 'rm\s+-[a-zA-Z]*r[a-zA-Z]*f'; then
  echo "BLOCKED: rm -rf detected ..." >&2
  exit 2
fi
```

A regex over the raw string cannot tell a command from a mention of one. All of
these were blocked in real sessions, and none of them deletes anything:

| Command | Why it was blocked |
|---|---|
| `grep -rn 'rm -rf' docs/` | the search pattern is the dangerous string |
| `python3 build.py  # the old cleanup used rm -rf` | it appears in a comment |
| `git log --grep='git reset --hard'` | it appears in a `--grep` value |
| `echo "never run git push --force on main"` | it appears in a quoted argument |
| `python3 - <<'PY' … PY` | it appears in a heredoc script body |

The defect is a text scan that fires on text that is data rather than
instruction. Its cost is the same as any guard that misfires: a guard that blocks
work an agent legitimately needs teaches everyone to route around it, and a guard
people route around protects nothing.

An earlier fix in the project this guard comes from ([#11], see
`THIRD-PARTY-NOTICES.md` in the kit repo) had already set the direction: it
stopped the guard grepping the whole JSON payload, because a `description` field
mentioning `git reset --hard` was blocking the command it described. The command
field was the right place to look; matching its text was still the wrong way to
look at it.

### Evaluation Criteria

1. **Precision.** Does a mention of a destructive command stay unblocked?
2. **Coverage.** Does the real command stay blocked, however it is spelled?
3. **Reachability.** Can it run in a bare PreToolUse hook, on Windows Git Bash?
4. **Latency.** It runs before *every* Bash call, so its cost is paid constantly.

### Alternatives Considered

**Keep the regexes, add negative lookarounds for quotes and comments.** Cheaper
to write, and wrong for the reason regular expressions are always wrong about
nesting: quoting in shell is recursive. `bash -c "grep 'rm -rf' x"` has a quoted
string inside a quoted string, and no amount of lookaround decides it.

**Shell out to a real parser (`bash -n`, `shfmt`, a Python `shlex` pass).**
Precise, and not reachable. `bash -n` reports syntax validity, not structure.
`shfmt` is not installed on a stock machine. Adding a Python dependency to a hook
that gates every Bash call trades one failure mode for a worse one — the guard
must work with nothing but bash and the tools already in `$PATH`.

**Ask the model to classify the command.** An LLM call before every Bash
invocation, to decide a question that is decidable syntactically. Latency and
cost both fail criterion 4.

## Decision

The guard parses the command and matches the **command word** of each segment.

A command string is split on `;`, `&&`, `||`, `|`, newlines and grouping
parentheses into segments. For each segment, token 0 is taken after stripping
leading `VAR=value` assignments and the wrappers that run something else
(`sudo`, `doas`, `env`, `command`, `nohup`, `exec`), then reduced to its base name so
`/bin/rm` and `C:\tools\rm.exe` both read as `rm`. Rules match that word and its
arguments — never the surrounding text.

Anything that is data stays data:

- quoted strings, single and double, including quotes spanning whitespace
- `#` comments, recognised only where a word starts
- heredoc bodies, dropped before parsing

Anything that is a command gets scanned as one, to the same standard:

- `sh -c` / `bash -c` string arguments (and `zsh`, `dash`, `ksh`, `busybox`),
  matching any short-flag cluster containing `c` (`-lc`, `-cx`, `-ec`) rather
  than an exact `-c` token — an exact match is one letter away from being a bypass
- `$(...)` and `` `...` `` substitution bodies
- `xargs`, `timeout`, and `find -exec` argument lists, which build a command out
  of their own arguments

Recursion is capped at `MAX_DEPTH` (4).

### Implementation note: why the tokenizer splits on whitespace first

The parser scans characters, and bash has no cursor into a string — advancing
means re-slicing the remainder, which is O(n) per step and O(n²) overall. The
project this guard comes from measured a 24KB command at about 7 s with the
character-by-character scan, on a hook that runs before every Bash call.
Splitting on whitespace first (`read -ra`, done in C) bounds the character scan
to one short piece, with quote and substitution state carried across pieces in
globals. Measured for this kit on 2026-12-07 (Windows 11, Git Bash, no `jq`,
three runs each, wall time of `bash pre-bash-guard.sh` with the JSON payload on
stdin, on a machine busy with other work): a 24KB command 1.8 to 2.0 s, an
87-character build-and-test command 0.43 to 0.85 s, most of it starting bash and
its helper processes. Timings on Linux will differ; measure there before quoting
a number.

### What the rules cover

The guard's original rules all protect the working tree: force push, `git reset
--hard`, `git clean -f`, `git checkout .`, `rm -rf`. This kit added the other
forms that lose work the same way: a force push through a `+` refspec, deleting
remote refs (`--delete`, `-d`, `:branch`, `--mirror`, `--prune`), `git restore .`
unless only `--staged`, `git branch -D`, and `rm -rf` on a target with a `..`
component, a leading `~` or a variable. That is the right scope for
one agent on one checkout, and the wrong scope for how the kit is actually used
— a developer box frequently runs several agents at once, and a build host runs
whatever CI puts on it.

So the rules extend to resources that outlive the current project:

| Rule | Reaches past the project because |
|---|---|
| `pkill`, `killall` | they match by name or pattern; `pkill -f cargo` or `pkill -f clang` does not know which process was yours |
| `kill` with a non-PID target | `kill $(pgrep -f MyApp)` kills every match, not the one you meant |
| `cmake --install` without `--prefix`, the `install` target, `make install` | they write to the install prefix, a system directory by default |
| `ccache --clear`, `conan upload`, `vcpkg integrate install` | they empty a cache every project shares, publish to a remote, or change user-wide build integration |
| recursive `rm` on `~/.conan2`, the vcpkg and ccache caches | every project on the machine builds from them |
| `cargo publish` (without `--dry-run`), `cargo yank`, `cargo owner`, `cargo login`, `cargo logout` | a published version cannot be overwritten, and the registry and the user's token are shared |
| `rustup self uninstall` | it removes every toolchain on the machine |
| recursive `rm` on `~/.cargo`, `~/.rustup`, `$CARGO_HOME`, `$RUSTUP_HOME` | every project on the machine builds from them |

`kill` against a numeric PID, a `%job` spec, or a `$VAR` holding one is allowed:
the agent already resolved a specific process, which is the distinction that
matters. `pgrep` is allowed — it only reads.

The cache rule fires on recursive `rm` whether or not `-f` was passed, and it is
checked before the build-output allowlist. `rm -rf ~/.cargo/target` ends in `target`
and `rm -rf ~/.conan2/build` ends in `build`, so the allowlist alone could have read
each as build output; the cache rule gives them their own reason (and a target that
starts with `~` is never on the allowlist).

Node and Python caches (`~/.npm`, `~/.cache/pip`) are deliberately not covered.
This is a C++ and Rust kit; `node_modules` appears in the allowlist only because some
repos carry front-end tooling.

### One guard for two languages (added 2026-12-13)

The C++ kit and the Rust kit each had this guard, with the same parser and different rules. They
are now one file. Two rules decided the merge:

- **What the guard blocks is the union of both kits.** `cargo publish` is as permanent in a C++
  repo as in a Rust one, and `make install` writes to a system directory whatever the repo holds.
  No block rule depends on the repo.
- **What the guard lets through depends on the repo.** The build-output allowlist is the one place
  where the two kits disagreed in a way that matters: the C++ kit allowed `rm -rf build`, `build-*`,
  `cmake-build-*`, `out` and `.vs`; the Rust kit allowed `rm -rf target`. A plain union would have
  let `rm -rf build` and `rm -rf out` through in a Rust repo, where those names are not build
  output and may be somebody's source. So each set applies only in a repo of its language
  (`lib/repo-lang.sh`: the kit's lock file when there is one, otherwise `CMakeLists.txt` and its
  relatives, or `Cargo.toml`, at the repo root). A repo with both gets both sets; a repo the guard
  cannot classify gets neither, and the delete is a question for the user.

The merge also found that the fallback used when `jq` is not installed never worked on macOS: the
`sed` program used `\|`, which GNU sed accepts in a basic regular expression and BSD sed does not.
It extracted nothing, the guard then judged the raw JSON, found no command word, and allowed
everything. The extraction is now an extended regular expression (`sed -E`), which both accept, and
`eng/test-hooks.sh` runs every guard case a second time with `jq` removed from `PATH`.

When the kit is loaded as a plugin, the guard also asks the user before a git command, because a
plugin cannot ship the `permissions.ask` rules a copied kit has. It asks through the same parser,
so it asks about the command word `git` and never about a mention of it.

### Adding a rule

Add a `check_<command>` function, dispatch to it from the `case` in
`check_segment`, and add both directions to `eng/test-hooks.sh` in the kit
repo: the command blocked, and a benign command that merely mentions it allowed.
A rule without the second test is the defect this ADR exists to prevent.

## Consequences

### Positive

- Mentions of destructive commands — in searches, comments, commit messages,
  documentation, and heredoc scripts — no longer block work.
- Coverage went up rather than down. `sudo rm -rf`, `/bin/rm -rf`,
  `xargs rm -rf`, `find -exec rm -rf`, and `bash -lc '…'` are now recognised
  as the commands they are.
- Rules read as rules. `check_git`, `check_rm` and friends work on words and
  flags, so the next rule is a `case` arm rather than another regex.
- Parsing happens inside the one bash process, with no subprocess per rule
  (reading the payload without `jq` still uses `sed`).

### Negative

- The guard is longer and is now a parser, which is a thing that can be wrong in
  more ways than a regex can.
- It approximates shell syntax. A `)` inside a quoted string inside a `$(...)`
  body can still confuse the substitution scan.
- Deliberate obfuscation still defeats it — `eval`, base64, a variable holding
  the command name. This is a guardrail against accidents, not a sandbox.

### Mitigations

- `eng/test-hooks.sh` in the kit repo runs both directions of every rule; the
  maintainer runs it after every hook change (`AGENTS.md` of the kit repo).
- Where the parse is uncertain the guard blocks rather than allows, keeping the
  direction [#11] chose: over-block, never under-block. A form it does not
  recognise at all (`eval`, a command name held in a variable) passes: the hook
  README says so.

[#11]: https://github.com/codewithmukesh/dotnet-claude-kit/pull/11
