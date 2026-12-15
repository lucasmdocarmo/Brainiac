# Maintain this repository

**Who this is for:** whoever keeps Brainiac healthy: runs the gate, changes the engine or the kit,
updates the backlog, and cuts a version.

This guide explains the gate and every script behind it, which files are generated and how to
regenerate them, how to make the common kinds of change so that the change is complete, and what to
do when a check fails. It assumes you have read [AGENTS.md](../../AGENTS.md).

## The gate

One command decides whether the repository is in a good state:

```bash
make check
```

It has two halves. Run a half alone while you work on that half.

The kit half takes under a minute and prints one summary line per step. This is a real run, on
macOS on 2026-12-14 (`make` echoes each command before running it):

```console
$ make check-kit
bash eng/check-kit.sh
   kit check: 17 rules, 12 hook scripts, 35 skills, 18 agents, 22 commands OK
bash eng/test-hooks.sh
   -   skipped, clang-format is not installed: the options the format hooks pass to clang-format
   hook check: 941 cases OK, 1 skipped (clang-format not installed)
bash eng/test-install.sh
   install check: 58 cases OK
bash eng/gen-skill-catalog.sh --check
python3 -I eng/gen-planning-views.py --check
planning views: 3 files match planning/tasks.json (revision 3)
bash eng/check-docs.sh
   docs check: 125 documents, links, command names and kit counts OK
```

A step that fails prints a line starting with `x` for every problem and a final count, and `make`
stops there with a non-zero exit status. `1 skipped` in the hook check means `clang-format` is not
installed on this machine: the one case that formats a real C++ file cannot run without it.

With the build folder already filled, the whole gate took 99 seconds on 2026-12-14, and the tests
ran for about one minute of that; a first build adds a few minutes. Three test files start real
compilers and sandboxed processes and take about half of the test time. It ends with 25 `test result` lines (200 tests passed, 0 failed,
9 ignored on that date) and the crash probe's last lines.

### What `make check-engine` runs

| Step | Command | What a pass proves |
|---|---|---|
| Format | `cargo fmt --all -- --check` | The source is formatted as rustfmt would format it |
| Lint | `cargo clippy --locked --offline --all-targets -- -D warnings` | No Clippy warning in the library, the binary, the tests or the examples |
| Build | `cargo build --locked --offline --all-targets` | Everything compiles from the locked dependencies without the network |
| Test | `cargo test --locked --offline` | The unit and integration tests pass |
| Crash probe | `cargo run --locked --offline --example storage_probe` | The artifact store survives a crash at each step of a write |

`--locked` refuses to change `Cargo.lock`; `--offline` refuses the network. A build that needs
either fails here instead of quietly fetching something. The engine's sandbox tests need macOS
(`/usr/bin/sandbox-exec`). The details are in
[engineering standards](../engine/engineering-standards.md).

### What `make check-kit` runs

| Step | Command | What a pass proves |
|---|---|---|
| Structure | `bash eng/check-kit.sh` | Headers, names, command and agent pairs, hook wiring, references, one version, manifest fresh |
| Hooks | `bash eng/test-hooks.sh` | Every case the hooks must block, allow or report, with and without `jq` |
| Installer | `bash eng/test-install.sh` | `eng/install-kit.sh` copies the right files, keeps yours, and is repeatable |
| Catalog | `bash eng/gen-skill-catalog.sh --check` | `docs/kit/skills.md` matches the skills' headers |
| Planning views | `python3 -I eng/gen-planning-views.py --check` | The three views in `planning/` match `tasks.json` |
| Documentation | `bash eng/check-docs.sh` | Links resolve, command names exist, kit counts are true, each guide has its frame |

This half needs `bash`, the standard tools and `python3`. It needs no Rust toolchain, which is why
CI can run it on Linux.

### A skipped test is reported, never hidden

The hook suite ends with a line such as:

```text
   hook check: 941 cases OK, 1 skipped (clang-format not installed)
```

A test that needs a tool you do not have is counted as skipped and named. Install the tool to run
it. A skip is not a pass: say so when you report the gate's result.

## The scripts in `eng/`

| Script | What it does | Changes files |
|---|---|---|
| `check-kit.sh` | Checks the kit's structure | No |
| `test-hooks.sh` | Tests the hooks. `ONLY=A,B` runs sections; `HOOKS=DIR` tests another copy | No |
| `test-install.sh` | Tests the installer in throwaway directories | No |
| `check-docs.sh` | Checks the documentation against the repository | No |
| `install-kit.sh` | Copies the kit into a repository (`--project DIR --lang cpp\|rust\|both [--dry-run]`). `brainiac init` does the same from the kit embedded in the binary; `tests/daily_cli.rs` compares the two trees | In the target repository only |
| `gen-manifest.sh` | Writes `kit/manifest.json`; `--check` only compares | `kit/manifest.json` |
| `gen-skill-catalog.sh` | Writes `docs/kit/skills.md`; `--check` only compares | `docs/kit/skills.md` |
| `gen-planning-views.py` | Writes the three views in `planning/`; `--check` only compares | `planning/*.md` |
| `audit-sources.py` | Accounts for every file of the projects Brainiac was consolidated from. Run by hand; needs those trees | `docs/consolidation-audit.md` |
| `rename-brand.sh` | The one-time rewrite of the product's name used during the consolidation. Kept as the record of what was changed | The directory it is given |
| `shared-copies.txt` | Data: the reference files that three C++ skills each hold a copy of | |

## Generated files

Never edit these by hand. Change the source and regenerate.

| File | Source | Regenerate with |
|---|---|---|
| `kit/manifest.json` | The files under `kit/`, `Cargo.toml` (version), `eng/shared-copies.txt` | `bash eng/gen-manifest.sh` |
| `docs/kit/skills.md` | The header of every `SKILL.md` | `bash eng/gen-skill-catalog.sh` |
| `planning/EXECUTION_ORDER.md`, `TRACEABILITY.md`, `VALIDATION.md` | `planning/tasks.json` | `python3 -I eng/gen-planning-views.py` |
| `Cargo.lock` | `Cargo.toml` | Cargo, when a dependency changes. That needs the network and is the user's decision |

## Common changes, start to finish

### Change engine code

1. Find the contract: the schema in `schemas/`, the tests in `tests/`, the document in
   `docs/engine/`.
2. Write a failing test for the new behaviour and watch it fail.
3. Change the code. Keep schemas, command output and exit codes as they are unless changing them
   is the task.
4. `make check-engine`.
5. If a command, schema, limit or error code changed, update its document; `bash eng/check-docs.sh`
   catches a command name that no longer exists.

### Add an engine command

The list `brainiac --json` prints is the public list of commands. A new command is complete when
it is in the code, in that list, in `brainiac --help`, has a test, and is in the command table of
[the engine index](../engine/README.md). The steps are in
[engineering standards](../engine/engineering-standards.md).

### Change a hook

Two test cases first, one that must block and one that must pass; then the hook; then
`bash eng/test-hooks.sh`. The procedure with an example is in [how the hooks are built](../kit/hooks.md).

### Add or change a skill, rule, command or agent

Follow [the authoring guide](../kit/authoring.md). In short: verify every fact, compile every
example, log the check in `docs/reviews/`, regenerate the manifest and the catalog, and run
`make check-kit`.

### Close a backlog task

1. Run the task's acceptance checks. Keep the commands and their output.
2. Write the record in `planning/records/` from `templates/task-execution-record.md`: what was
   run, what it showed, what could not be run.
3. Set the task's and its actions' `status` in `planning/tasks.json` and add the record under
   `evidence`. `verified` requires the record; code without its acceptance run is `implemented`.
4. `python3 -I eng/gen-planning-views.py`, then `make check-kit`.

More in [`planning/README.md`](../../planning/README.md).

### Record a design decision

Add an entry to [`docs/decisions.md`](../decisions.md) from
`templates/architecture-decision.md`: the context, the options weighed, the decision and its
consequences. A decision about the kit's hooks goes in `kit/.claude/knowledge/decisions/`, because
it ships with the kit.

### Cut a version

1. Set the version in `Cargo.toml`, in the `brainiac` entry of `Cargo.lock`, and in
   `kit/.claude/.claude-plugin/plugin.json`.
2. `bash eng/gen-manifest.sh` (the manifest carries the version).
3. Add the entry to `CHANGELOG.md`: what a user would notice, as Added, Changed, Fixed, Removed.
4. `make check`. `eng/check-kit.sh` fails if the three version numbers differ.
5. Tagging and publishing are the user's actions.

## Continuous integration

`.github/workflows/check.yml` runs on every push and pull request, with read-only permissions:

| Job | Runner | Runs | Why this runner |
|---|---|---|---|
| `engine` | macOS | `make check` | The engine's sandbox is macOS Seatbelt |
| `kit` | Ubuntu | `make check-kit` | The kit's scripts must also work with GNU `sed`, `awk` and a newer `bash` |

A job that did not run has not passed. Do not describe a workflow as green from reading the file.

## Records are not rewritten

`planning/records/` and `docs/reviews/` hold what was true when each file was written. They may
name files, commands and spellings that have changed. Do not correct them; add a dated line. That
is why `eng/check-docs.sh` does not check them.

## When a check fails

| Message | Meaning | Fix |
|---|---|---|
| `kit/manifest.json is stale` | A file under `kit/` was added, removed or renamed | `bash eng/gen-manifest.sh` |
| `docs/kit/skills.md is stale` | A skill header changed | `bash eng/gen-skill-catalog.sh` |
| `gen-planning-views` reports a difference | `tasks.json` changed | `python3 -I eng/gen-planning-views.py` |
| `link to …, which does not exist` | A document links to a moved or missing file | Fix the link |
| `shows 'brainiac …', which is not a command of the CLI` | A document shows a command that does not exist | Correct the example, or add the command to the list in `src/lib.rs` if it is new |
| `says 'N skills' but the kit has: …` | A document states an old count | Correct the number |
| `no '**Who this is for:**' line` | A guide lacks its frame | Add the line; see "Changing the documentation" in AGENTS.md |
| `version …` mismatch in `kit check` | The three version numbers differ | Make them equal, regenerate the manifest |
| A hook case fails only in section N | The rule needs something only `jq` decoded | Make the rule work on the `sed` fallback's output |
| `error: the lock file … needs to be updated but --locked was passed` | `Cargo.toml` changed without `Cargo.lock` | Update the lock deliberately; never drop `--locked` from the gate |
| An engine test fails with a sandbox error on Linux | Supervised execution needs macOS | Run the engine half on macOS |

## Safety when maintaining

The three rules of [AGENTS.md](../../AGENTS.md) apply to maintenance too: no git command without
the user's authorization for that action, no paid model usage (`brainiac provider live` and
`provider smoke` are the operator's), and nothing published or installed. The gate itself needs
none of the three.

**Read next:** [engineering standards](../engine/engineering-standards.md) for the engine,
[the authoring guide](../kit/authoring.md) for the kit, and
[`planning/README.md`](../../planning/README.md) for the backlog.
