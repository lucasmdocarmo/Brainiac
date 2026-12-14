# Brainiac Consolidation, Stage 1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Everything in `brainiac/Brainiac`, `brainiac/braniac-cpp` and `brainiac/braniac-rust` works from `braniac-ai/Brainiac` as one project with one kit, one check command and rewritten documentation.

**Architecture:** The engine (Rust crate) is brought to the repository root byte-for-byte, then revised under its own test suite. The two kits are merged into one tree, `kit/.claude`, with a shared core and two language packs; every existing hook test is carried into one suite before any hook is merged. Documentation is rewritten last, against the final layout.

**Tech Stack:** Rust 1.96.0 (edition 2024), Cargo, GNU Make, bash 3.2-compatible shell scripts, `jq` (optional at run time), Markdown, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-13-brainiac-consolidation-design.md`. Stage 2 (the `brainiac kit` commands and kit skill packaging) gets its own plan once this plan's final gate passes.

## Paths

- `NEW` = `/Users/lucasmariano/Documents/Brainiac/braniac-ai/Brainiac` (the only tree that is written)
- `ENG` = `/Users/lucasmariano/Documents/Brainiac/brainiac/Brainiac` (read-only)
- `CPP` = `/Users/lucasmariano/Documents/Brainiac/brainiac/braniac-cpp` (read-only)
- `RUST` = `/Users/lucasmariano/Documents/Brainiac/brainiac/braniac-rust` (read-only)

## Global Constraints

- `ENG`, `CPP` and `RUST` are never modified, moved or deleted. Build output goes to `NEW/target` or the scratchpad.
- No git command that changes anything (add, commit, push, reset, init, config) without the user's explicit request. Each task ends with a **Checkpoint** step in place of a commit: run the task's gate and tick the task. If the user has authorized local commits, the checkpoint also commits with the message given.
- The product name is `Brainiac` (text), `brainiac` (paths, markers, plugin name), `BRAINIAC` (the file `BRAINIAC.md` and all-caps headings). The strings `braniac-dotnet` and `dotnet-claude-kit` are other projects' real names and stay as they are.
- One version, `0.5.0`, in `Cargo.toml` and `kit/.claude/.claude-plugin/plugin.json`.
- No safety rule is weakened. Merge rule for guards: what a guard blocks is the union of both kits; what a guard lets through applies only in a repo detected as that language.
- Evidence is moved, never edited: `ENG/planning/records/*`, `CPP/docs/reviews/*`, `RUST/docs/reviews/*`, both `docs/source-review.md`.
- No engine change may alter a JSON schema under `schemas/`, a CLI output schema, an exit code or any behaviour an existing test asserts. A finding that would is written up, not fixed.
- The engine core gains no JS/TS/Python runtime dependency. Shell scripts under `eng/` and `kit/` run on macOS bash 3.2 and on Linux bash 5; no `mapfile`, no associative arrays, no GNU-only `sed`/`grep` flags.
- The engine baseline is 171 tests passed, 0 failed, 9 ignored. The kit baseline is 138 (C++) and 123 (Rust) hook cases, of which 3 and 2 fail on this machine.
- Plain language in everything written: short sentences, the reason next to the rule, no marketing.

## Platform Facts

Claude Code behaviour this plan relies on, checked against the Claude Code documentation at code.claude.com on 2026-12-13 (pages: memory, plugins/components, plugins/manifest-reference, plugin-marketplaces, plugins/loading, hooks, settings, skills). P5's exact JSON is re-read on the hooks page immediately before Task 4 Step 6 is built; if it differs, this table is corrected first.

| # | Fact | Used by |
| --- | --- | --- |
| P1 | Every `.md` under `.claude/rules/`, subdirectories included, loads. A YAML header `paths:` (a list of quoted globs, brace expansion allowed) limits a rule to sessions that touch matching files; a rule without it loads at launch. `paths` is the only header field Claude Code reads; `description` and `alwaysApply` are ignored without an error. | Task 5 |
| P2 | A plugin ships skills, commands, agents, hooks (`hooks/hooks.json`) and a few other component types. Rules, permission rules and a root `settings.json` are not plugin components; a `CLAUDE.md` at the plugin root is not loaded. | Tasks 4, 5 |
| P3 | The manifest is `<plugin-root>/.claude-plugin/plugin.json`; only `name` is required; `displayName` is recognised. A marketplace file `<repo>/.claude-plugin/marketplace.json` needs `name`, `owner`, `plugins`; an entry needs `name` (equal to the manifest's) and `source`; a relative source starts with `./` and has no `..`. Install: `claude plugin marketplace add <owner>/<repo>`, then `claude plugin install <plugin>@<marketplace>`. Development: `claude --plugin-dir ./kit/.claude`. | Tasks 5, 8 |
| P4 | `SessionStart` matchers are `startup`, `resume`, `clear`, `compact`, `fork`. Context is added with `{"hookSpecificOutput":{"hookEventName":"SessionStart","additionalContext":"..."}}` on stdout. | Task 4 |
| P5 | A `PreToolUse` hook asks the user with `{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"ask","permissionDecisionReason":"..."}}` and exit 0. Exit 2 blocks and shows stderr. Across hooks, deny beats ask beats allow. | Task 4 |
| P6 | `CLAUDE_PROJECT_DIR` is set for every hook. `CLAUDE_PLUGIN_ROOT` is set for a plugin's hooks; whether a settings-declared hook also sees it is not documented, so no hook may use it to decide which mode it runs in. `${CLAUDE_PLUGIN_ROOT}` is substituted in skill, command and agent bodies. | Task 4 |
| P7 | A hook registered by a plugin and by project settings runs twice, and matching hooks run in parallel. There is no deduplication across the two. | Task 4 |
| P8 | A `PostToolUse` hook adds context with `hookSpecificOutput.additionalContext` and `"hookEventName":"PostToolUse"`. | Task 4 |
| P9 | Plugin commands are invoked as `/<plugin>:<file>`, skills as `/<plugin>:<dir>`, agents as `<plugin>:<name>`. | Task 8 |

## Review Focus

Conditions the spec implies that the carried-over tests do not exercise. Each has a test in the task named.

1. **A repo with no language marker at its root** (a Meson or Bazel C++ project, a crate in a subdirectory). Expected: every block still applies; no build-directory delete is allowed; hooks never fail. Test in Task 3 (`ctx none`).
2. **A mixed C++ and Rust repo.** Expected: both allow-lists apply, both formatters dispatch by extension, both test summaries work. Test in Task 3 (`ctx mixed`) and Task 4.
3. **A formatter or `jq` missing from the machine.** Expected: hooks exit 0 and say nothing; the test suite reports the case as skipped with the tool's name, and the skip count is printed. Test in Task 4.
4. **A file path containing spaces or a quote.** Expected: the format and protect hooks treat it as one path. Test in Task 4.
5. **The kit loaded as a plugin and also copied into the project.** The two copies of each hook run in parallel (P7). Expected: context is injected once, a file is formatted once, git approval is asked once, and every guard still blocks. Test in Task 4.

---

## File Structure

```
NEW/
  Cargo.toml Cargo.lock rust-toolchain.toml Makefile .gitignore .gitattributes
  README.md AGENTS.md CLAUDE.md CHANGELOG.md THIRD-PARTY-NOTICES.md
  .claude-plugin/marketplace.json
  .github/workflows/check.yml
  src/ tests/ examples/ schemas/ templates/        engine, from ENG
  kit/
    manifest.json                                  every kit file: owner, kind; shared-copy groups
    templates/AGENTS.md.template  AGENTS.section.md.template  CLAUDE.md.template
    repo/.github/copilot-instructions.md  repo/.cursor/rules/brainiac.mdc
    .claude/
      .claude-plugin/plugin.json
      settings.json
      brainiac/BRAINIAC.md  brainiac/cpp.md  brainiac/rust.md
      rules/00-brainiac.md agents.md git-workflow.md hooks.md
      rules/cpp/{coding-style,cpp-standard,error-handling,hot-path,performance,security,testing}.md
      rules/rust/{coding-style,error-handling,hot-path,performance,security,testing}.md
      hooks/hooks.json README.md
      hooks/{pre-bash-guard,protect-sensitive-files,claude-billing-guard,pre-edit-format-snapshot,
             post-edit-format,post-test-summary,session-context,git-approval}.sh
      hooks/lib/{hook-input,format-state,crate-edition,repo-lang,kit-mode}.sh
      skills/<35 folders>   commands/<22 files>   agents/<18 files>
      knowledge/decisions/{007-command-word-guard,template}.md
      fixes/{INDEX,TEMPLATE}.md
  eng/check-kit.sh  test-hooks.sh  check-docs.sh  check-planning.sh  audit-sources.sh
  docs/architecture.md requirements.md decisions.md roadmap.md
  docs/engine/  docs/kit/  docs/guides/
  docs/reviews/cpp/  docs/reviews/rust/            moved evidence
  docs/consolidation-audit.md
  planning/tasks.json TRACEABILITY.md EXECUTION_ORDER.md VALIDATION.md FEATURE_TASKS.md records/
```

`inject-compact-context.sh` is renamed `session-context.sh` because it now also runs at startup in plugin mode. `git-approval.sh` and `lib/repo-lang.sh` are new.

---

### Task 1: Bring the engine over and prove it is unchanged

**Files:**
- Create in `NEW`, copied byte-for-byte from `ENG`: `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `Makefile`, `.gitignore`, `.gitattributes`, `src/`, `tests/`, `examples/`, `schemas/`, `templates/`, `planning/`
- Not copied yet (rewritten in Task 8): `README.md`, `AGENTS.md`, `CONTINUE_WORK.md`, `docs/`, `.github/`

**Interfaces:**
- Produces: a building crate at `NEW` root; `make check` as the engine gate.

- [ ] **Step 1: Copy.** Use `cp -R` (or `rsync -a` without `--delete`) for the listed paths. Do not copy `ENG/target`, `ENG/.git` or any `.DS_Store`.
- [ ] **Step 2: Prove the copy is identical.** Run: `diff -r -x .DS_Store ENG/src NEW/src` and the same for `tests`, `examples`, `schemas`, `templates`, `planning`, plus `cmp` on the five root files. Expected: no output.
- [ ] **Step 3: Run the gate.** Run in `NEW`: `make check`. Expected: exit 0; the `test result` lines sum to 171 passed, 0 failed, 9 ignored; the storage probe prints `after-result-commit: EvidenceIntact`.
- [ ] **Step 4: Checkpoint.** Message if commits are authorized: `chore: import the Brainiac engine unchanged`.

### Task 2: One kit tree, renamed, with a structure check

**Files:**
- Create: `kit/.claude/skills/` (23 folders from `CPP`, 12 from `RUST`), `kit/.claude/commands/` (11 + 11), `kit/.claude/agents/` (9 + 9), `kit/.claude/fixes/`, `kit/.claude/knowledge/decisions/template.md`
- Create: `eng/check-kit.sh` (from `CPP/eng/check-kit.sh`, extended)
- Create: `eng/rename-brand.sh` (kept in the repo: Stage 2's upgrade notes cite it)

**Interfaces:**
- Produces: `bash eng/check-kit.sh` exits 0 and prints one summary line `kit check: <r> rules, <h> hook scripts, 35 skills, 18 agents, 22 commands OK`; exits 1 with one `   x   <problem>` line per failure.

- [ ] **Step 1: Copy** the skills, commands, agents, `fixes/` and the decision template verbatim. Skill names and command and agent file names do not change.
- [ ] **Step 2: Write `eng/rename-brand.sh <dir>`.** It rewrites, in `*.md`, `*.sh`, `*.json`, `*.template`, `*.mdc` under `<dir>`, in this order: `.claude/braniac/BRANIAC.md` → `.claude/brainiac/BRAINIAC.md`; `braniac-cpp:` and `braniac-rust:` (plugin namespace and markers) → `brainiac:`; `braniac-cpp` and `braniac-rust` as a product name → `Brainiac`; `BRANIAC` → `BRAINIAC`; `Braniac` → `Brainiac`; remaining `braniac` → `brainiac`. It never touches the strings `braniac-dotnet` or `dotnet-claude-kit`. It prints each changed file once.
- [ ] **Step 3: Run it on `kit/`,** then read the diff of every sentence that contained `braniac-cpp` or `braniac-rust` as a product name. Phrases such as "braniac-cpp, the C++ edition of BRANIAC" become "Brainiac"; fix by hand any sentence the script left ungrammatical.
- [ ] **Step 4: Extend `eng/check-kit.sh`.** Keep every existing check, with `kit="$repo/kit/.claude"`. Add:
  - version: the `version` in `Cargo.toml` `[package]` equals the `version` in `plugin.json`;
  - parity: for every `commands/cpp-X.md` there is `commands/rust-X.md` and the reverse; the same for `agents/`;
  - brand: no match for `braniac` (case-insensitive) under `kit/` or `eng/` except `braniac-dotnet`, and except `eng/rename-brand.sh` and `eng/check-kit.sh` themselves;
  - the "text from another edition" check keeps its word list (`dotnet|nuget|csharp|azure|aiden|upstart`) and its `dotnet-claude-kit` exemption.
  The manifest and shared-copy checks are added in Task 5.
- [ ] **Step 5: Run.** `bash eng/check-kit.sh`. Expected at this point: failures only for things later tasks create (missing `settings.json`, `hooks.json`, `plugin.json`, and `.claude/rules/...` or `.claude/hooks/...` paths not yet present). List them; they are the acceptance list for Tasks 3 to 5. Skill, command, agent, parity and brand checks pass.
- [ ] **Step 6: Checkpoint.** `feat(kit): merge both kits' skills, commands and agents under one name`.

### Task 3: One hook test suite, before any hook is merged

**Files:**
- Create: `eng/test-hooks.sh`
- Create: `kit/.claude/hooks/lib/repo-lang.sh`
- Create (temporary, deleted in Task 4): `kit/.claude/hooks-cpp/`, `kit/.claude/hooks-rust/` holding each kit's hooks, renamed by `eng/rename-brand.sh`

**Interfaces:**
- Produces: `repo_langs [dir]` in `lib/repo-lang.sh`: prints `cpp`, `rust`, both (one per line) or nothing. Source of truth, in order: the `languages` array of `<dir>/.claude/brainiac/kit.lock.json` when the file exists; otherwise `cpp` when `<dir>` contains any of `CMakeLists.txt`, `CMakePresets.json`, `meson.build`, `conanfile.txt`, `conanfile.py`, `vcpkg.json`, and `rust` when it contains `Cargo.toml`. `dir` defaults to `$CLAUDE_PROJECT_DIR`, then to the current directory. No `jq` requirement: the lock is read with `sed`.
- Produces: test helpers `ctx <cpp|rust|mixed|none>` (sets `CLAUDE_PROJECT_DIR` to a fixture directory created in a temp dir, with the matching marker files), `expect`, `bash_guard`, `billing`, `protect`, `expect_summary`, `skip <tool> <description>`, and a variable `HOOKS` naming the hook directory under test.
- Produces: the summary line `hook check: <n> cases OK, <s> skipped (<tools>)` or `hook check: <f> of <n> case(s) failed, <s> skipped`, exit 1 on any failure.

- [ ] **Step 1: Write `lib/repo-lang.sh` and its cases** in `eng/test-hooks.sh`: four fixture directories; `repo_langs` prints `cpp`, `rust`, both, nothing; a lock file listing `["rust"]` in a directory that also has `CMakeLists.txt` prints only `rust`.
- [ ] **Step 2: Carry every case over.** Section A: the cases marked "the same in every edition" in both files, once (they are identical; verify with `diff` of the two sections first). Section B: every remaining `CPP` case, under `ctx cpp`. Section C: every remaining `RUST` case, under `ctx rust`. No case is dropped or reworded; where the two kits name the same command with different expectations, keep both under their own context.
- [ ] **Step 3: Run the suite against the old hooks** to prove the harness is faithful: `HOOKS=kit/.claude/hooks-cpp bash eng/test-hooks.sh --only A,B` and `HOOKS=kit/.claude/hooks-rust bash eng/test-hooks.sh --only A,C`. Expected: the same five failures as the baseline (format cases and the CTest summary case), nothing else.
- [ ] **Step 4: Diagnose the five baseline failures** with systematic debugging before changing anything: reproduce one case by hand with `bash -x`, find the cause, write it down in the task notes. Each ends as: a hook bug (fixed in Task 4 with its case kept), a test bug (fixed here), or a missing tool (the case calls `skip`). `clang-format` is not installed on this machine, so the two C++ format cases that need the real tool are expected to become skips; the cases that use a fake formatter on `PATH` must pass.
- [ ] **Step 5: Add the Review Focus cases 1 and 2** as Section D, marked expected-to-fail until Task 4: under `ctx none`, `rm -rf build` and `rm -rf target` are blocked while `git push --force`, `cargo publish` and `cmake --install build` are blocked; under `ctx mixed`, `rm -rf build` and `rm -rf target` are both allowed; under `ctx rust`, `rm -rf build` is blocked and `conan upload` is blocked; under `ctx cpp`, `rm -rf target` is blocked and `cargo publish` is blocked.
- [ ] **Step 6: Checkpoint.** `test(kit): one hook suite carrying every case from both kits`.

### Task 4: Merge the hooks

**Files:**
- Create: `kit/.claude/hooks/*.sh`, `hooks/lib/*.sh` (list in File Structure), `kit/.claude/hooks/hooks.json`, `kit/.claude/settings.json`, `kit/.claude/hooks/README.md`
- Delete: `kit/.claude/hooks-cpp/`, `kit/.claude/hooks-rust/`
- Modify: `eng/test-hooks.sh`

**Interfaces:**
- Consumes: `repo_langs`, the test helpers.
- Produces: the hook set wired identically in `settings.json` (commands start `bash "$CLAUDE_PROJECT_DIR/.claude/hooks/...`) and `hooks.json` (`bash "${CLAUDE_PLUGIN_ROOT}/hooks/...`).

**Two copies of one hook (P6, P7).** `lib/kit-mode.sh` provides `kit_mode`, which prints `copied` when the running script's own directory is `$CLAUDE_PROJECT_DIR/.claude/hooks`, and `plugin` otherwise; and `stands_down`, which returns 0 when the mode is `plugin` and `$CLAUDE_PROJECT_DIR/.claude/hooks/<this script's name>` exists. It decides from the script's location, never from `CLAUDE_PLUGIN_ROOT`. The three guards (`pre-bash-guard`, `protect-sensitive-files`, `claude-billing-guard`) never stand down: two blocks are harmless and a missed block is not. The other hooks (`pre-edit-format-snapshot`, `post-edit-format`, `post-test-summary`, `session-context`, `git-approval`) call `stands_down && exit 0` first, so when both copies run in parallel only the project's copy acts.

- [ ] **Step 0: `lib/kit-mode.sh` and its cases.** Fixtures: a project with the kit copied, and a plugin directory outside it. Cases: a hook run from the project copy reports `copied` and does not stand down; the same hook run from the plugin directory against that project stands down; run from the plugin directory against a project without the kit it reports `plugin` and does not stand down.

- [ ] **Step 1: `pre-bash-guard.sh`.** Start from the `CPP` file. The parser and the git, `rm` and process rules are shared (confirm with `diff` that lines outside the language sections are identical in both kits). Add the Rust rule functions (`check_cargo` and the rustup rules) and their dispatch beside the CMake ones. `cache_re` becomes the union of both kits' patterns. `safe_re` is built from `repo_langs`: `node_modules` always; `build`, `build-*`, `cmake-build-*`, `out`, `.vs` when `cpp` is detected; `target` when `rust` is detected. Run: `bash eng/test-hooks.sh --only A,B,C,D`. Expected: all guard cases pass, including Section D.
- [ ] **Step 2: `protect-sensitive-files.sh`.** Union of both files' `case` arms: `conan.lock`, `cmakeuserpresets.json`, `cargo.lock`, the Cargo credentials block. Add a case each way for a path with a space (`my dir/Cargo.lock` blocked, `my dir/src/main.rs` allowed).
- [ ] **Step 3: Format hooks.** `pre-edit-format-snapshot.sh` and `post-edit-format.sh` dispatch on the extension: the `CPP` extension list runs the `clang-format` branch, `*.rs` runs the `rustfmt` branch with `lib/crate-edition.sh`; anything else exits 0. The state file holds `<state> <formatter> [edition]`. The state directory name becomes `brainiac-format-<uid>`. Both hooks call `stands_down && exit 0` first (Review Focus 5); `post-edit-format.sh` also deletes the state file after reading it. Its message uses the P8 JSON shape, as both kits' hooks do today. Add cases: a path with a space is formatted; a second `post` call with no new `pre` changes nothing and prints nothing; the plugin copy run against a project that has the kit changes nothing and prints nothing; with the formatter absent from `PATH` both hooks exit 0 silently.
- [ ] **Step 4: `post-test-summary.sh`.** Two independent branches selected by the command word (`ctest`, or `cargo` plus `test`), each with its kit's parser unchanged. Add a case: a command containing both (`ctest ... && cargo test`) reports each tool's result.
- [ ] **Step 5: `session-context.sh`** (was `inject-compact-context.sh`). It prints the shared block, then one block per language from `repo_langs` (both when none is detected). It takes the trigger from the hook input's `source` field and writes the P4 JSON shape (the text goes in `additionalContext`, escaped with `json_string` from `lib/format-state.sh`). Behaviour: `stands_down && exit 0` first. On `compact`, print. On `startup`, print only when `kit_mode` is `plugin`; the startup text also states `Brainiac kit files: <dir>. A path written as .claude/<x> in a Brainiac file is <dir>/<x>.`, where `<dir>` is the parent of the script's own directory. It runs no git. Cases: compact in each context prints the right language blocks; startup from a plugin in a project without the kit prints the kit path; startup from a plugin in a project with the kit prints nothing; startup from a copied kit prints nothing.
- [ ] **Step 6: `git-approval.sh`** (new, PreToolUse on `Bash|PowerShell`). When the command's first word of any segment is `git` (reuse the guard's command-word parser; never match command text), it writes the P5 JSON with the reason `Brainiac: git commands need your approval` and exits 0. It is wired only in `hooks.json`, so it exists only in plugin mode, and it calls `stands_down && exit 0` first: in a project that has the kit copied, `settings.json` already asks. Cases: `git status` asks in plugin mode; `echo git` and `grep git README.md` do not; a copied install is silent. Re-read P5 on the hooks page before building; if the shape differs, correct the Platform Facts table first. If asking turns out to be impossible, stop and report: the plugin then cannot ask before git, and the documentation in Task 8 must say so.
- [ ] **Step 7: `claude-billing-guard.sh`.** Unchanged except one rule: block `brainiac provider live` and `brainiac provider smoke` (also `cargo run ... -- provider live|smoke` and a path ending in `/brainiac`) with the message `starts a paid model call. The operator runs this themselves, with their own host configuration.` Cases: both blocked; `brainiac provider schema`, `brainiac provider egress-check --file x` and `brainiac provider wire-replay ...` allowed.
- [ ] **Step 8: Wire.** `settings.json`: the `permissions.ask` rules for git unchanged; the hook entries of both old files with the renamed script; `git-approval.sh` is wired only in `hooks.json`; `session-context.sh` on `SessionStart` with matcher `compact` in `settings.json` and `startup|compact` in `hooks.json`.
- [ ] **Step 9: `hooks/README.md`.** One table: hook, event, what it blocks or does, what it does not cover (PowerShell is not parsed by the bash guard; `sudo` and system package managers are not blocked), which language's rules are gated.
- [ ] **Step 10: Delete `hooks-cpp/` and `hooks-rust/`; run the whole suite.** `bash eng/test-hooks.sh`. Expected: 0 failures; skipped cases only for tools not installed, each named in the summary line.
- [ ] **Step 11: Checkpoint.** `feat(kit): one hook set for C++, Rust and mixed repos`.

### Task 5: Kit core documents, rules, templates, manifest and plugin files

**Files:**
- Create: `kit/.claude/brainiac/{BRAINIAC,cpp,rust}.md`, `kit/.claude/rules/*.md`, `rules/cpp/*.md`, `rules/rust/*.md`, `kit/.claude/knowledge/decisions/007-command-word-guard.md`, `kit/templates/*`, `kit/repo/*`, `kit/.claude/.claude-plugin/plugin.json`, `.claude-plugin/marketplace.json`, `kit/manifest.json`
- Modify: `eng/check-kit.sh`, every command, agent and skill file that names a moved path

**Interfaces:**
- Produces: `kit/manifest.json` with this shape, which Stage 2's CLI reads:

```json
{
  "schema": "brainiac-kit-manifest/v1",
  "version": "0.5.0",
  "files": [
    { "path": ".claude/hooks/pre-bash-guard.sh", "owner": "core", "kind": "hook" }
  ],
  "sharedCopies": [
    { "name": "benchmarking-and-statistics.md",
      "paths": [".claude/skills/advanced-cpp-engineering/references/benchmarking-and-statistics.md",
                ".claude/skills/code-reviewer-cpp/references/benchmarking-and-statistics.md",
                ".claude/skills/low-latency-hpc-engineering/references/benchmarking-and-statistics.md"] }
  ]
}
```

`owner` is `core`, `cpp` or `rust`. `kind` is one of `rule`, `hook`, `hook-lib`, `settings`, `foundation`, `skill`, `command`, `agent`, `decision`, `fix`, `template`, `pointer`, `plugin`. `path` is relative to `kit/`. `files` is sorted by path. There are nine `sharedCopies` groups (the nine file names are listed in the spec's source analysis; regenerate the list with `shasum`).

- [ ] **Step 1: `BRAINIAC.md`.** Shared sections, written once from the two files: the git rule, the billing rule (with the spec's single statement of it, including the engine sentence), publishing, installing and machine-wide state (union of both kits' lists, grouped by tool), comments and documentation, working on an existing repo, know before you claim, progress log. It ends with: "The language foundations and verification commands are in `.claude/brainiac/cpp.md` and `.claude/brainiac/rust.md`. Read the one for the language you are working in."
- [ ] **Step 2: `brainiac/cpp.md` and `brainiac/rust.md`.** Each kit's "five foundations", "commands" and the language-specific part of "comments and documentation" (the code example), moved without changing a technical statement.
- [ ] **Step 3: Rules.** `00-brainiac`, `agents`, `git-workflow`, `hooks`: one file each, the word "C++"/"Rust" replaced by "C++ and Rust"; `00-brainiac` carries the union of the two "nothing leaves the repo" sentences. Language rules move to `rules/cpp/` and `rules/rust/` with the header `paths:` set to that language's globs (C++: the extension list of the format hook, plus `CMakeLists.txt`, `*.cmake`, `CMakePresets.json`; Rust: `**/*.rs`, `**/Cargo.toml`, `**/build.rs`) and `description` kept (Claude Code ignores it; the structure check and human readers use it). `alwaysApply` is removed from every rule. The four shared rules have no `paths:` and load at launch.
- [ ] **Step 4: Repoint references.** Every `.claude/rules/<name>.md` reference to a moved rule becomes `.claude/rules/cpp/<name>.md` in C++ files and `.claude/rules/rust/<name>.md` in Rust files; references to `inject-compact-context.sh` become `session-context.sh`; references to a language's foundations or commands in `BRAINIAC.md` become the language file. Run: `bash eng/check-kit.sh`. Expected: the "refers to ... which is not in the kit" check passes with zero failures.
- [ ] **Step 5: Decision 007.** One record: the shared decision text, then the rule lists of both kits.
- [ ] **Step 6: Templates and pointer files.** `AGENTS.section.md.template` with the marker `<!-- brainiac:begin: written by Brainiac; a kit upgrade replaces this section, so edit outside it -->` / `<!-- brainiac:end -->` and the safety-rule list being the union. `CLAUDE.md.template` and `AGENTS.md.template` keep `{{NAME}}`, `{{BRAINIAC}}` and `{{VERIFY}}`, and gain `{{LANGUAGE}}`; the per-language verify commands and review-instruction examples from both kits are kept in `kit/templates/verify.cpp.md`, `verify.rust.md`, `review.cpp.md`, `review.rust.md` for Stage 2's CLI to insert. One Cursor pointer `kit/repo/.cursor/rules/brainiac.mdc` and one `copilot-instructions.md`.
- [ ] **Step 7: Plugin files.** `plugin.json`: `name` `brainiac`, `version` `0.5.0`, a description covering both languages with the counts from the structure check, `author` `{ "name": "Brainiac" }`, keywords `cpp`, `rust`, `brainiac`, `safety`, `code-review`. `marketplace.json`: `name` `brainiac`, `owner` `{ "name": "Brainiac" }`, and one plugin entry with `name` `brainiac`, `source` `./kit/.claude` and the same description (P3). `check-kit.sh` gains: the marketplace entry's `name` equals the manifest's `name`, and its `source` directory contains `.claude-plugin/plugin.json`.
- [ ] **Step 8: `kit/manifest.json` and its checks.** Write the manifest (generate the file list with `find`, assign owners by rule: `rules/cpp`, `brainiac/cpp.md`, `templates/*.cpp.md`, the 23 C++ skill folders, `cpp-*` commands and agents are `cpp`; the Rust counterparts are `rust`; everything else is `core`). Add to `eng/check-kit.sh`: every file under `kit/` except `manifest.json` is listed exactly once; every listed file exists; the files of each `sharedCopies` group are byte-identical; no two files under `skills/` are byte-identical unless they are in one group; `manifest.json` `version` equals `Cargo.toml`.
- [ ] **Step 9: Skill headers.** For each of the 35 `SKILL.md`: the header has exactly `name` and `description`, `name` equals the folder, and the description still names the language. Fix any that differ. Any factual error noticed while editing is fixed and logged as a dated line at the end of that skill's review log under `docs/reviews/` (the log is appended to, never rewritten).
- [ ] **Step 10: Gate.** `bash eng/check-kit.sh && bash eng/test-hooks.sh`. Expected: both exit 0.
- [ ] **Step 11: Checkpoint.** `feat(kit): shared core, scoped language rules, manifest and plugin files`.

### Task 6: Revise the engine code

**Files:**
- Modify: `src/lib.rs`, `src/main.rs`; other `src/` files only for findings accepted in Step 4
- Create: `src/cli.rs` (command table and exit-code mapping)
- Test: `tests/foundation.rs` (existing assertions on help and `--json` output stay as they are), unit tests in `src/cli.rs`

**Interfaces:**
- Produces: `pub(crate) const COMMANDS: &[&str]` in `src/cli.rs`, the single list both the JSON command listing and a help-coverage test use; `pub fn exit_code(value: &serde_json::Value) -> u8` in `src/cli.rs`, returning 3 for an observed failure and 0 otherwise.

- [ ] **Step 1: Pin current behaviour.** Add unit tests in `src/cli.rs` before moving code: for each schema the condition in `src/main.rs:51-79` tests, one JSON value that must map to 3 and one that must map to 0 (for example `{"schema":"brainiac-check-result/v1","success":false}` → 3, with `true` → 0; `{"schema":"brainiac-workflow-report/v1","guard":{"kind":"ready"}}` → 0, `"blocked"` → 3; `{"report":{"schema":"brainiac-verification-report/v1","checksSatisfied":false}}` → 3). Add a test that the `--json` listing printed today equals `COMMANDS` joined, and that every entry of `COMMANDS` appears in the help text.
- [ ] **Step 2: Run** `cargo test --locked --offline cli`. Expected: FAIL, `src/cli.rs` does not exist.
- [ ] **Step 3: Move the logic** into `src/cli.rs` as a `match` on the schema string, and build the JSON listing from `COMMANDS`. `src/main.rs` calls `exit_code`. Output bytes for `--help`, `--version` and `--json` do not change. Run `make check`. Expected: exit 0, 171 + new tests passed.
- [ ] **Step 4: Independent review.** Dispatch one reviewer per area with the code, not a conclusion: (a) `policy.rs`, `authority.rs`, `executor.rs`, `patch.rs`; (b) `journal.rs`, `supervisor.rs` and `src/supervisor/`; (c) `provider.rs` and `src/provider/`; (d) the rest. Each returns findings with file, line, mechanism, failing scenario and severity. Verify every finding against the code before accepting it.
- [ ] **Step 5: Triage** into `docs/engine/review-2026-12.md`: **fixed here** (a defect, or a maintainability fix that passes Global Constraints), each with a failing test written first; **deferred** (would change a schema, an exit code or tested behaviour), each written as a candidate backlog item with the scenario. No finding is silently dropped.
- [ ] **Step 6: Gate.** `make check`. Expected: exit 0; every pre-existing test still passes.
- [ ] **Step 7: Checkpoint.** `refactor(engine): single command table and exit-code mapping; review fixes`.

### Task 7: One check command and CI

**Files:**
- Modify: `Makefile`
- Create: `.github/workflows/check.yml`

- [ ] **Step 1: `Makefile`.** `check` depends on two targets: `check-engine` (the five existing commands, unchanged and in the same order) and `check-kit` (`bash eng/check-kit.sh`, `bash eng/test-hooks.sh`, `bash eng/check-docs.sh`, `bash eng/check-planning.sh`; the last two are created in Tasks 8 and 9 and added then).
- [ ] **Step 2: Workflow.** Job `engine`: `macos-latest`, 15-minute timeout, `permissions: contents: read`, checkout with `persist-credentials: false`, `rustc --version --verbose`, `cargo fetch --locked`, `make check`. Job `kit`: `ubuntu-latest`, 10-minute timeout, same permissions and checkout, `make check-kit`. Triggers: `push`, `pull_request`.
- [ ] **Step 3: Gate.** `make check` in `NEW`. Expected: exit 0.
- [ ] **Step 4: Checkpoint.** `build: one make check for engine and kit; CI for both`.

### Task 8: Rewrite the documentation

**Files:**
- Create: `README.md`, `AGENTS.md`, `CLAUDE.md`, `CHANGELOG.md`, `THIRD-PARTY-NOTICES.md`, `docs/architecture.md`, `docs/requirements.md`, `docs/decisions.md`, `docs/roadmap.md`, `docs/engine/{authority-and-policy,snapshots-workspaces-evidence,actions-and-checks,planning,supervision-and-completion,providers,skills-and-agents,engineering-standards}.md`, `docs/kit/{overview,hooks,skills,authoring,plugin}.md`, `docs/guides/{use-the-kit,run-the-offline-loop,maintain}.md`, `docs/reviews/README.md`, `planning/records/README.md`, `eng/check-docs.sh`
- Move verbatim: `CPP/docs/reviews/*` → `docs/reviews/cpp/`, `RUST/docs/reviews/*` → `docs/reviews/rust/`, `CPP/docs/source-review.md` → `docs/reviews/cpp/source-review.md`, `RUST/docs/source-review.md` → `docs/reviews/rust/source-review.md`, `ENG/docs/SOURCE_ANALYSIS.md` and `ENG/docs/BLUEPRINT_INTEGRATION.md` → `docs/` unchanged (the user's default for open question 3)
- Modify: `examples/README.md` and the `README.md` files under `examples/` only where a link target moved

**Source map** (what each new file is written from):

| New file | Written from |
| --- | --- |
| `docs/engine/authority-and-policy.md` | `ENG/docs/AUTHORITY.md`, the authority section of `ARCHITECTURE.md`, `PROVIDER_SECURITY.md` (egress part) |
| `docs/engine/snapshots-workspaces-evidence.md` | `ARCHITECTURE.md` (target, workspace, state), README sections on snapshot, workspace, evidence, journal |
| `docs/engine/actions-and-checks.md` | `LOCAL_ACTIONS.md`, `PROJECT_CHECKS.md`, `VERIFICATION_AND_SKILL_SELECTION.md` (verification part) |
| `docs/engine/planning.md` | `FEATURE_SPECIFICATIONS.md`, `TASK_PLANNING.md`, `SCRIPTED_REASONING.md` |
| `docs/engine/supervision-and-completion.md` | `WORKFLOW_SUPERVISOR.md`, `REPAIR_REVIEW_CANCELLATION.md`, `COMPLETION_AND_EXPORT.md` |
| `docs/engine/providers.md` | `PROVIDER_INTEGRATION.md`, `PROVIDER_RUNTIME.md`, `PROVIDER_SECURITY.md`, `DIRECT_PROVIDERS.md` |
| `docs/engine/skills-and-agents.md` | `SKILLS_AND_AGENTS.md`, `NATIVE_SKILLS.md`, `VERIFICATION_AND_SKILL_SELECTION.md` (selection part) |
| `docs/engine/engineering-standards.md` | `ENGINEERING_STANDARDS.md` |
| `docs/roadmap.md` | `EXECUTION_PLAN.md`, `CONTINUE_WORK.md`, both kit roadmaps |
| `docs/decisions.md` | `DECISIONS.md` (ADR-001 to ADR-026, text unchanged), a pointer to kit decision 007; ADR-027 is added in Task 9 |

- [ ] **Step 1: Write `eng/check-docs.sh` first.** It fails when: a relative Markdown link in any `*.md` outside `docs/reviews/`, `planning/records/` and `docs/superpowers/` points at a file that does not exist; a file outside those folders and outside `CHANGELOG.md`/`THIRD-PARTY-NOTICES.md` contains `braniac` other than `braniac-dotnet`; a `brainiac <command>` shown in a fenced `bash`/`sh`/`text` block of `README.md` or `docs/guides/*` starts with a command not in `src/cli.rs` `COMMANDS`; a number the docs state about the kit (skills, commands, agents, hook cases) differs from what `check-kit.sh` and `test-hooks.sh` print. Run it. Expected: FAIL (no docs yet).
- [ ] **Step 2: Move the evidence** and write the two index files. Each index states: these are dated records; paths and names inside them are as they were on the record's date (the kits were named `braniac-cpp` and `braniac-rust`; the engine lived under another directory).
- [ ] **Step 3: Root files.** `README.md`: what Brainiac is in three sentences; a diagram of the two surfaces; "Use the kit in a repo" (manual copy steps until Stage 2's CLI exists, and plugin install per Platform Fact P3, with the table of what each mode gives); "Run the engine" (build, `make check`, the three most useful commands); status table by milestone and kit phase; where to read next. `AGENTS.md`: layout, commands, and the merged rules for changing the engine and the kit (every rule from the three source files, deduplicated; the git rule; the billing rule). `CLAUDE.md` imports `AGENTS.md`. `CHANGELOG.md`: a 0.5.0 entry for the consolidation, then the three histories under headings that name the old project. `THIRD-PARTY-NOTICES.md`: both source tables merged with paths updated, each MIT text once.
- [ ] **Step 4: `docs/architecture.md`, `requirements.md`, `decisions.md`, `roadmap.md`.** Every status statement is checked against `planning/tasks.json` and the baseline numbers. The roadmap states what is verified, what is implemented and unverified (BRC-030, BRC-031) and what is planned, with the next steps `CONTINUE_WORK.md` gives.
- [ ] **Step 5: `docs/engine/*.md`** per the source map. A contract statement (a limit, an error code, a field name, a refusal condition) is carried over exactly and checked against the code it describes; where the source document and the code disagree, the code wins and the difference is listed in `docs/engine/review-2026-12.md`. Each document is written from zero as teaching material (user instruction, 2026-12-13): who it is for, the idea in plain words, how it works, a worked example with output that was actually produced by running the command in `NEW`, common mistakes, and what to read next. Project history is told once, in `docs/roadmap.md`.
- [ ] **Step 6: `docs/kit/*.md` and `docs/guides/*.md`.** `skills.md` is the catalog: one table per language, generated from the `SKILL.md` headers so it cannot drift (the generation command is given in `authoring.md`). `authoring.md` carries the kit's verification rules (every fact checked against a primary source, examples compiled, version-sensitive statements carry their version, books read never copied).
- [ ] **Step 7: Gate.** `bash eng/check-docs.sh`, then add it to `check-kit` in the `Makefile` and run `make check`. Expected: exit 0.
- [ ] **Step 8: Plain-language pass.** Reread every rewritten file once for: a term used before it is defined, two words for one thing, a sentence that restates its neighbour. Fix in place.
- [ ] **Step 9: Checkpoint.** `docs: one documentation set for engine and kit`.

### Task 9: Record the decision and the backlog

**Files:**
- Modify: `docs/decisions.md`, `planning/tasks.json`, `planning/TRACEABILITY.md`, `planning/EXECUTION_ORDER.md`, `planning/FEATURE_TASKS.md` (moved here from `ENG/docs/FEATURE_TASKS.md`), `planning/VALIDATION.md`
- Create: `planning/records/BRC-074.md`, `eng/check-planning.sh`

**Interfaces:**
- Produces: tasks `BRC-074` (kit consolidation: this plan; status set by Step 4), `BRC-075` (kit commands in the CLI; planned), `BRC-076` (kit skills as engine packages; planned), `BRC-077` (selection of kit skills into reasoning context; planned, depends on BRC-076); milestone `K1` "Kit track" in `tasks.json` `milestones`.

- [ ] **Step 1: Write `eng/check-planning.sh` first.** It fails when: `tasks.json` does not parse; a task ID in `tasks.json` is missing from `FEATURE_TASKS.md` or `TRACEABILITY.md`; a `depends_on` names an unknown task; a task's `milestone` is not in `milestones`; a task with status `verified` has an empty `evidence` list. Use `jq`; the script exits 1 with a clear message when `jq` is absent. Run it against the unmodified files. Expected: exit 0 (if it fails, the finding is recorded and the views are corrected by hand as part of this task).
- [ ] **Step 2: ADR-027** in `docs/decisions.md`: one product from three trees; the single billing rule; the kit track beside the provider milestones and why it may be verified while M3 is open; BRC-072 unchanged and how it relates; the provenance change Stage 2 will make.
- [ ] **Step 3: Backlog.** Add milestone `K1` and the four tasks with the fields every task has (`id`, `milestone`, `title`, `status`, `priority`, `depends_on`, `requirements`, `deliverables`, `acceptance`, `actions`, `evidence`). `BRC-074` links BR-23 and BR-01; its acceptance is this plan's final gate. Add the tasks to an execution wave `K1-W01`/`K1-W02` and amend `execution_policy.order` with one sentence for the kit track. Update the counts every view states (77 tasks) and add the rows by hand.
- [ ] **Step 4: Evidence record** `planning/records/BRC-074.md` from `templates/task-execution-record.md`: the commands run, the numbers observed, the machine, what is not covered (no CI run observed; no `clang-format` on this machine; skills not factually re-verified). Set `BRC-074` to `verified` only after Task 10's gate passes; until then `implemented`.
- [ ] **Step 5: Gate.** Add `check-planning.sh` to `check-kit`; `make check`. Expected: exit 0.
- [ ] **Step 6: Checkpoint.** `docs(planning): ADR-027 and the kit track`.

### Task 10: Account for every source file and close the stage

**Files:**
- Create: `eng/audit-sources.sh`, `docs/consolidation-audit.md`

- [ ] **Step 1: Write `eng/audit-sources.sh ENG CPP RUST`.** For every file in the three trees (excluding `.git`, `target`, `.DS_Store`) it prints one row: source path, outcome, destination. Outcomes: `identical` (same bytes at the destination), `renamed-brand` (identical after `eng/rename-brand.sh`), `merged` or `rewritten` or `dropped` (taken from a hand-maintained table inside the script that names the destination or the reason). It exits 1 when a source file has no outcome.
- [ ] **Step 2: Run it** and write the result to `docs/consolidation-audit.md` with a summary count per outcome. Expected: exit 0; every `dropped` row has a reason (for example the two marker files `braniac-cpp.json` and `braniac-rust.json`, replaced by `Cargo.toml`).
- [ ] **Step 3: Final gate, from a clean build.** `cargo clean` in `NEW`, then `make check`. Expected: exit 0; engine tests all pass with the count recorded; hook suite 0 failures with skips named; docs and planning checks pass.
- [ ] **Step 4: Confirm the sources are untouched.** `find ENG CPP RUST -newer <the design file> -type f -not -path '*/target/*' -not -name .DS_Store`. Expected: no output.
- [ ] **Step 5: Independent review of the whole tree** by a fresh reviewer given the spec and this plan: anything the spec requires that is missing, any safety rule weakened, any evidence file edited. Fix what it finds; rerun the final gate.
- [ ] **Step 6: Set `BRC-074` to `verified`,** complete its record with the final numbers, rerun `make check`.
- [ ] **Step 7: Checkpoint.** `chore: stage 1 complete`. Report to the user: what passed, what was skipped and why, what was deferred, and that nothing is committed or pushed unless they asked.

---

## Self-Review Notes

- Spec coverage: goals 1, 2, 3, 5 and the plugin half of 6 are Tasks 1 to 10; goal 4 and the `kit` commands are Stage 2 by design. The spec's "five failing hook cases diagnosed first" is Task 3 Step 4. "File-level audit" is Task 10. "Engine code revision" is Task 6. "Skill revision, all 35" is Task 2 Step 3 and Task 5 Steps 4 and 9.
- The Platform Facts were checked against the documentation on 2026-12-13 and changed three things in this plan: hooks decide their mode from their own location, not from `CLAUDE_PLUGIN_ROOT`; non-guard hooks stand down in a project that has the kit, because two copies run in parallel; session context is written as JSON.
