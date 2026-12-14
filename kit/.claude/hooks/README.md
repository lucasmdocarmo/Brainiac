# The Brainiac hooks

**Who this is for:** anyone who uses the kit and wants to know what runs on their machine, and
anyone who is about to change a hook.

A *hook* is a shell script that Claude Code runs by itself at a fixed moment: before a tool is
used, after it, or when a session starts. The model does not choose to run a hook and cannot skip
one. That is why the kit's safety rules are hooks as well as written rules: a written rule is read
and can be forgotten, a hook runs every time.

The kit has seven hooks. Three are **guards** (they can stop a tool call), four are **helpers**
(they never stop anything).

## What each hook does

| Hook | Runs | Kind | What it does |
|---|---|---|---|
| `pre-bash-guard.sh` | before every Bash command | guard | Blocks commands that lose work or reach past the repo |
| `claude-billing-guard.sh` | before every Bash and PowerShell command | guard | Blocks anything that could start paid Claude usage |
| `protect-sensitive-files.sh` | before every Edit, Write and NotebookEdit | guard | Blocks edits to secrets, keys, lockfiles and `.git/` |
| `pre-edit-format-snapshot.sh` | before every Edit and Write | helper | Notes whether the file is already formatted |
| `post-edit-format.sh` | after every Edit and Write | helper | Formats the file, only if it was formatted before |
| `post-test-summary.sh` | after every Bash command | helper | Says so when a test run ran no tests or had failures |
| `session-context.sh` | at session start and after compaction | helper | Puts the kit's essential rules in front of the model |

A guard stops a call by exiting with status 2; what it printed goes back to the model as the
reason. A helper always exits 0.

## The Bash guard

It reads the command Claude is about to run and decides by the **command words**: the program
name at the start of each part of the command, after splitting on `;`, `&&`, `||`, `|` and
newlines and looking inside `bash -c '…'`, `$(…)` and similar wrappers. Text that only *mentions*
a dangerous command is not a command word.

```console
$ echo '{"tool_input":{"command":"cargo test && git push --force origin main"}}' | bash pre-bash-guard.sh
BLOCKED: Force push detected. Use regular push or discuss with the user first.
$ echo $?
2
$ echo '{"tool_input":{"command":"grep -rn \"rm -rf\" docs/"}}' | bash pre-bash-guard.sh
$ echo $?
0
```

The first command is blocked because `git` is a command word in its second part. The second is
allowed: `rm -rf` appears only inside an argument of `grep`. The reasoning, the alternatives that
were rejected and the measurements are in
[`../knowledge/decisions/007-command-word-guard.md`](../knowledge/decisions/007-command-word-guard.md).

**Blocked in every repo:**

| What | Examples | Why |
|---|---|---|
| Destructive git | `git push --force`, `git reset --hard`, `git clean -f`, `git checkout -- .`, `git branch -D`, `git stash drop`/`clear`, `--no-verify` | They discard work that may exist nowhere else |
| Recursive force-delete outside build output | `rm -rf src`, `rm -rf ~/project`, `rm -rf .` | See "Build output" below |
| A cache every project shares | `rm -rf ~/.conan2`, `~/.cargo`, `~/.rustup`, the vcpkg and ccache caches; `ccache --clear` | Every project on the machine builds from them |
| Installing outside the repo | `cmake --install` with no `--prefix`, `make install`, the `install` target, `vcpkg integrate install` | They write to system or user-wide directories |
| Publishing | `cargo publish` (not `--dry-run`), `cargo yank`, `cargo owner`, `cargo login`/`logout`, `conan upload` | A published version cannot be taken back |
| Removing toolchains | `rustup self uninstall` | It removes every toolchain on the machine |
| Killing by name | `pkill`, `killall`, `kill $(pgrep …)` | A name matches processes that are not yours |

**Build output: allowed only in a repo of that language.** `rm -rf` on a build directory is
routine, but which names are build directories depends on the repo:

| Repo has, at its root | `rm -rf` allowed on |
|---|---|
| `CMakeLists.txt`, `CMakePresets.json`, `meson.build`, `conanfile.txt`/`.py` or `vcpkg.json` (C++) | `build`, `build-*`, `cmake-build-*`, `out`, `.vs` |
| `Cargo.toml` (Rust) | `target` |
| both | both lists |
| neither | neither |
| any repo | `node_modules`, paths under `/tmp` |

So the same command gets a different answer in two repos, which is the point:

```console
$ cd my-rust-repo && echo '{"tool_input":{"command":"rm -rf build"}}' | bash pre-bash-guard.sh
BLOCKED: rm -rf detected in a project directory. Verify the target path is intentional.
$ cd my-cpp-repo && echo '{"tool_input":{"command":"rm -rf build"}}' | bash pre-bash-guard.sh
$ echo $?
0
```

In a Rust repo `build` is not something Cargo creates, so it may be somebody's source. A repo can
also state its languages itself, in `.claude/brainiac/kit.lock.json`
(`{"languages": ["cpp", "rust"]}`); that file, when present, decides instead of the root files.
The detection is in [`lib/repo-lang.sh`](lib/repo-lang.sh).

## The billing guard

Work stays inside the interactive session the user started. The guard blocks, in Bash and in
PowerShell:

- calls to `api.anthropic.com` or `console.anthropic.com`;
- commands that set, export or print an Anthropic API key or token (`ANTHROPIC_API_KEY`,
  `ANTHROPIC_AUTH_TOKEN`, `CLAUDE_CODE_OAUTH_TOKEN`, `CLAUDE_API_KEY`);
- headless Claude runs: `claude -p`, `claude --print`, `claude plugin eval`, `claude setup-token`,
  also through `npx`;
- the Brainiac engine's two commands that call a model provider on the operator's account:
  `brainiac provider live` and `brainiac provider smoke`, also through `cargo run -- …`.

```console
$ echo '{"tool_input":{"command":"claude -p \"summarise this\""}}' | bash claude-billing-guard.sh
BLOCKED: Headless or batch Claude runs ('claude -p', 'claude plugin eval', 'claude setup-token') can bill a Claude API or Console account. Billing a Claude API or Claude Console account is not authorized: work inside this interactive session only.
```

A search may mention those names (`grep -rn ANTHROPIC_API_KEY .` is how you find a leaked key), but
it may not expand the variable, which would print the key.

## The file guard

Blocks an Edit or Write whose target is one of these, in every repo:

| File | Why |
|---|---|
| `.env`, `.env.*` | Environment files hold secrets; the user edits them |
| `*.pem`, `*.key`, `*.pfx`, `*.p12`, `*.jks`, `*.keystore` | Key material is never written by an agent |
| `Cargo.lock`, `conan.lock`, `package-lock.json`, `yarn.lock`, `pnpm-lock.yaml` | The package manager writes lockfiles |
| `CMakeUserPresets.json` | A developer's personal presets, not shared |
| Cargo's `credentials.toml` | It holds the registry token |
| anything under `.git/` | Git internals |

```console
$ echo '{"tool_input":{"file_path":"/work/app/.env"}}' | bash protect-sensitive-files.sh
Blocked: '/work/app/.env' is an environment file. Environment files hold secrets; the user edits them manually.
```

## The format hooks

Two hooks work as a pair so that **a diff holds only the change that was asked for**.

1. Before the edit, `pre-edit-format-snapshot.sh` runs the formatter in check mode and records one
   word for the file: `clean` (already formatted), `dirty` (not formatted) or `new` (does not exist
   yet).
2. After the edit, `post-edit-format.sh` formats the file only when the word was `clean` or `new`.

A file that was not formatted before is left exactly as the edit wrote it. Formatting it would
bury a three-line change under hundreds of whitespace lines that nobody asked for.

The extension picks the formatter: `clang-format` with the repo's `.clang-format` for C and C++
(no `.clang-format` above the file means there is no style to apply, and nothing is changed);
`rustfmt` with the crate's edition and the repo's `rustfmt.toml` for Rust. When the formatter is
not installed the hooks do nothing. The record lives in a private directory under `$TMPDIR`, never
in the repo.

## The test summary

A test run that ran nothing looks like a pass. CTest reports success when it finds no tests, and
`cargo test` reports success when a name filter matches nothing. After such a run this hook adds
one sentence to what the model sees:

```console
$ cargo test nothing_matches        # run by Claude; the hook then adds:
cargo test ran 1 test binaries and no test at all: this run checked nothing. Check the test name filter, that the tests are in a #[cfg(test)] module or in tests/, and the package or target selected.
```

After a run with failures it names the failed tests and how to rerun one. A passing run adds
nothing.

## The session context

After Claude Code compacts a long conversation, the rules read at the start are among the things
that were summarised. `session-context.sh` states the essentials again: the safety rules, then the
notes for the repo's language (C++, Rust, or both). It runs no git command, because git needs the
user's authorization and this hook runs unasked.

## Two ways to load the kit

| | Copied into the repo | Installed as a plugin |
|---|---|---|
| Where the hooks are | `<repo>/.claude/hooks/` | the plugin's own directory |
| Wired by | `.claude/settings.json` | `hooks/hooks.json` |
| Git needs the user's approval through | `permissions.ask` in `settings.json` | the Bash guard, which asks (a plugin cannot ship permission rules) |
| Session context at startup | not needed: the rules in `.claude/rules/` load by themselves | yes: a plugin cannot ship rules, so the hook states them and says where the kit's files are |

**Both at once.** If the kit is copied into a repo *and* installed as a plugin, Claude Code runs
both copies of every hook, at the same time. The helpers must act once (a file formatted twice at
the same moment can be corrupted), so the plugin's copy of a helper checks whether the repo has its
own copy and, if so, does nothing. The guards never stand down: two blocks are harmless and a
missed block is not. The check is in [`lib/kit-mode.sh`](lib/kit-mode.sh).

## What the hooks need

`bash` and the standard tools (`sed`, `awk`, `grep`). `jq` is used when present; without it the
hooks read the JSON with `sed`, and the test suite runs every guard case a second time with `jq`
removed to prove the answers are the same. `clang-format` and `rustfmt` are needed only by the
format hooks.

## Limits you should know

- **PowerShell commands are not parsed by the Bash guard.** The billing guard covers PowerShell;
  the destructive-command rules cover Bash only. In plugin mode a git command run through
  PowerShell is not asked about.
- **A command the guard cannot read is not blocked.** `eval "$x"`, a command name held in a
  variable, or a base64-encoded script reach the shell unread. The written rule covers this case:
  never reword, wrap or encode a blocked command (`../rules/hooks.md`).
- **`sudo` and system package managers** (`apt`, `brew`, `dnf`) are not blocked by a hook. The
  written rule "nothing on the machine changes without the user" applies.
- **Build directories with other names** (`bin`, `dist`, `_build`) are not on the list; deleting
  one is a question for the user.
- **Only the repo's root is looked at** to tell the language. A crate in a subdirectory of an
  otherwise unmarked repo is not detected, and nothing extra is allowed. That is the safe direction.

## Changing a hook

1. Write the test case first, in `eng/test-hooks.sh` in the Brainiac repository: one case the
   change must block and one it must still allow. Run it and watch the new case fail.
2. Change the hook. Keep the first line of every guard's decision a match on command words, never
   on raw text.
3. Run `bash eng/test-hooks.sh`. Every case must pass, with and without `jq`.
4. If the change alters what is blocked or allowed, update this file and the decision record.

A guard that blocks a command by mistake stops real work, and a guard that allows one by mistake
loses it. That is why each change carries a case in each direction.

**Read next:** the decision record
[`007-command-word-guard.md`](../knowledge/decisions/007-command-word-guard.md) for why the guard
is built this way, and [`../rules/hooks.md`](../rules/hooks.md) for what the model is told to do
when a guard blocks.
