# Brainiac consolidation design

Date: 2026-12-13. Status: draft for approval, revised after an independent builder check against
the source trees. Nothing described here is built yet.

## Intent

Brainiac becomes one project: an AI harness and an engineering tool for C++ and Rust work.
Today it is three separate trees that were written apart:

| Source (read-only input) | What it is | Size |
| --- | --- | --- |
| `brainiac/Brainiac` | Rust library `brainiac_core` and CLI `brainiac`: a governed engineering loop (inspect, specify, plan, patch, build, test, repair, review, export) | 79 Rust files, about 17,500 lines; 9,300 lines of tests |
| `brainiac/braniac-cpp` | Kit v0.4.1 for C++ repos: rules, hooks, 23 skills, 11 commands, 9 agents | 346 files |
| `brainiac/braniac-rust` | Kit v0.3.0 for Rust repos: rules, hooks, 12 skills, 11 commands, 9 agents | 209 files |

The result lives in `braniac-ai/Brainiac`, a Git repository whose remote is
`github.com/lucasmdocarmo/Brainiac`. The three source trees are inputs and are not modified.

Why: the kits and the CLI solve the same problem from two ends. The kits make an AI coding agent
behave well inside a repo through instructions and guard hooks. The CLI puts the model outside and
has deterministic code decide what is allowed and what counts as done. One product with both ends
is more useful than three, and the kits' own roadmaps already plan a CLI that was never built.

## Terms

- **Engine**: the Rust library and CLI.
- **Kit**: the files that go into a client repo or load as a Claude Code plugin: rules, hooks,
  settings, skills, commands, agents, templates.
- **Pack**: the language-specific part of the kit (`cpp` or `rust`).
- **Core**: the part of the kit both languages share.

## Goals

1. Everything that works today works from the new folder: the engine builds and its full suite
   passes; the kit's structure check and hook tests pass.
2. One harness written once. Shared hooks, settings, safety rules and templates exist in a single
   copy. Language content lives in the two packs.
3. One name, one version, one check command, one set of maintainer rules.
4. The engine and the kit are connected: the CLI installs and maintains the kit in a repo, and the
   engine's skill loader validates every kit skill as a package with a content identity.
5. Documentation is written from zero as one coherent set that teaches: every project `.md`
   file explains what the thing is, why it exists, how it works and how to use it, with worked
   examples whose commands and outputs were actually run. (Revised on the user's instruction,
   2026-12-13. The first draft said "shorter than the three it replaces"; that no longer holds.)
   Dated evidence records and the skills' technical content are not part of this rewrite.
6. One Claude Code plugin, `brainiac`, covers both languages and can be installed from the
   repository. What the plugin delivers on its own is stated under "Two ways to load the kit".

## Non-goals

- No new engine milestones. M3 live-provider acceptance (BRC-030, BRC-031, BRC-035) and M4 to M7
  stay planned exactly as they are.
- No re-verification of every technical statement in the 35 skills against primary sources in
  this project. The kits' review logs record that pass (C++ on 2026-11-30, Rust on 2026-12-07).
  This project restructures and consistency-checks the skills and fixes errors it meets. A full
  factual re-review is a later, separately tracked pass.
- No new skills, and no rebalancing of the two packs (C++ has 23 skills, Rust has 12).
- No rewrite of the engine's architecture. The crate layout and its verified contracts stay.
- No commit, push, publication or deletion of the source trees. Git actions happen only when the
  user asks for them.

## Anti-goals

These would make the result a failure even if it builds:

- A safety rule made weaker. Every guard blocks at least what it blocked before.
- An evidence record rewritten. Dated verification records and review logs describe what was
  checked on a date; editing them falsifies them.
- A check that passes because it was loosened, skipped silently or replaced by a mock.
- A kit that only works as a plugin, or only as copied files. Both must keep working.
- The three old trees changed or removed as a side effect.

## Constraints found in the sources

- **Engine rules** (`Brainiac/AGENTS.md`): Rust core, no JS/TS/Python runtime dependency for the
  core; `planning/tasks.json` is the authoritative backlog and scope changes need a decision
  record; a task is marked verified only with evidence.
- **Kit rules** (both `AGENTS.md`): every hook change gets a test case each way; versions in the
  marker file and `plugin.json` move together; imported content keeps its notice; safety rules are
  not weakened.
- **Licences**: `THIRD-PARTY-NOTICES.md` in both kits reproduces two MIT notices
  (dotnet-claude-kit, ECC). 30 skills carry a `NOTICE.md`. These must travel with the content.
- **Skill loader limits** (`src/skills.rs`): a file is at most 65,536 bytes; a validation run
  covers at most 32 packages and 1 MiB; a manifest lists at most 64 references; provenance
  accepts only `reuse: "original"`; a manifest names only Markdown files and rejects `..`. Every
  kit file is under the size limit (largest: 59,083 bytes). The C++ skills total 4.5 MB and the
  Rust skills 2.2 MB, so a pack cannot be validated in one run; the largest single skill is 493 KB
  and fits.
- **Skill selection limits** (`src/skills/selection.rs`): the context a run may load is capped at
  32,768 bytes and 16 items of 4,096 bytes, and selection fails when an applicable package does
  not fit. A kit `SKILL.md` is 9.6 to 29.7 KB. Kit skills cannot be selected into a reasoning
  context without changing these verified M2 limits.
- **Claude Code plugins** carry skills, commands, agents and hooks. They carry no rules, no
  permission settings and no `CLAUDE.md`. The kit's files name each other by project path
  (`.claude/skills/...`, `.claude/rules/...`) about 1,670 times; those paths exist only when the
  kit is copied into a repo.
- **Tools on this machine**: Rust 1.96.0, CMake 4.4.2 and Apple clang are installed.
  `clang-format`, `clang-tidy` and `shellcheck` are not.
- **Baseline today** (2026-12-13, this machine): the engine's full `make check` passes in the old
  tree: formatting, Clippy with warnings denied, the locked offline build, 171 tests passed, 0
  failed, 9 ignored (the ignored ones are child entry points that parent tests invoke), and the
  storage probe. Both kits pass `check-kit.sh`. `test-hooks.sh` fails 3 of 138 cases (C++) and 2 of
  123 (Rust): four are format-hook cases and one is the CTest summary case.
- **The target repository uses the SHA-256 object format.** GitHub has historically refused such
  repositories. The remote currently has no branches.

## Approaches considered

**A. Integrated, in stages (chosen by the user).** One repository, one shared kit core with two
packs, one check command and rewritten documentation first. Then the CLI gains the kit commands and
the skill loader accepts kit skills. More work; it yields one product.

**B. Side by side.** Same layout and deduplication, but the engine and the kit stay independent.
Faster and lower risk; it leaves two products in one repository and the kit CLI still unbuilt.

**C. Kit first, engine reduced to an installer.** Rejected before it was offered: it discards the
verified engine, which is the part that cannot be recreated from instructions.

The user picked A on 2026-12-13.

## Design

### Name and version

- The product is **Brainiac** everywhere: text, paths, markers, plugin name. The kits' spelling
  `BRANIAC`/`braniac` is replaced. The marked section in a client `AGENTS.md` becomes
  `<!-- brainiac:begin ... -->`. The two old markers are recognised only to detect and report an
  old install.
- One version for the whole product, **0.5.0**, in `Cargo.toml` and the plugin manifest. The
  structure check fails when they differ. The separate marker files
  (`braniac-cpp.json`, `braniac-rust.json`) go away; `Cargo.toml` marks the root.

### Repository layout

```
Brainiac/
  Cargo.toml  Cargo.lock  rust-toolchain.toml  Makefile
  README.md  AGENTS.md  CLAUDE.md  CHANGELOG.md  THIRD-PARTY-NOTICES.md
  .claude-plugin/marketplace.json     lists the one plugin, source ./kit/.claude
  .github/workflows/check.yml
  src/  tests/  examples/  schemas/  templates/      the engine, as today
  kit/
    manifest.json                     every kit file: owner (core | cpp | rust) and kind
    .claude/                          plugin root; also what is copied into a repo as .claude/
      .claude-plugin/plugin.json      name "brainiac"
      settings.json
      brainiac/BRAINIAC.md            shared safety rules and working rules
      brainiac/cpp.md  rust.md        each language's five foundations and verify commands
      rules/                          shared rules: 00-brainiac, agents, git-workflow, hooks
      rules/cpp/  rules/rust/         language rules, scoped to that language's files
      hooks/                          one set of hooks for both languages
      skills/                         35 skills, names unchanged
      commands/  agents/              cpp-* and rust-*, names unchanged
      knowledge/decisions/  fixes/
    templates/                        AGENTS.md, AGENTS section, CLAUDE.md (per language parts)
    repo/                             Copilot and Cursor pointer files
  eng/                                check-kit.sh, test-hooks.sh, gen-skill-manifests.sh
  docs/                               see "Documentation"
  planning/                           backlog, traceability, records (engine evidence, unchanged)
```

The engine stays at the repository root as a single crate. Moving it into a workspace would change
every path its verified records name and buys nothing now.

`kit/.claude` keeps the double use both kits already rely on: the same tree is a plugin root and
the directory copied into a client repo.

### One kit: core and packs

What is shared is written once:

- `settings.json`, `hooks.json`, the hook library, the billing guard, `fixes/`, the decision
  template: already identical in both kits.
- `BRAINIAC.md`: the git, billing, publishing and installing rules, comments and documentation,
  working on an existing repo, know before you claim, progress log. The language's "five
  foundations" and "commands" sections move to `brainiac/cpp.md` and `brainiac/rust.md`.
- Rules `00-brainiac`, `agents`, `git-workflow`, `hooks`: the two copies differ only in the word
  "C++" or "Rust".
- Decision record 007 (command-word guard): one record covering both languages' rules.

What stays per language:

- Rules `coding-style`, `error-handling`, `testing`, `performance`, `hot-path`, `security`, and
  C++'s `cpp-standard`. They move to `rules/cpp/` and `rules/rust/` and get a `paths:` header so
  Claude Code loads each only when a file of that language is read or edited. Today all of them
  load in every session; their current `alwaysApply` header is not a Claude Code field and is
  removed.
- All skills, commands and agents. The mirrored pairs (`cpp-review` and `rust-review`, and so on)
  stay as two files because their procedures differ in substance. The structure check enforces
  parity: every `cpp-X` command and agent has a `rust-X`, with the same header fields.

Hooks become one set that serves a C++ repo, a Rust repo or a mixed one:

| Hook | Merged behaviour |
| --- | --- |
| `pre-bash-guard.sh` | The shared parser and the git, `rm` and process rules once; then both rule sets: CMake, make/ninja install, Conan, vcpkg, ccache, and Cargo, rustup, crate publishing. Protected shared caches are the union. Directories that `rm -rf` may delete are gated by language: `build`, `build-*`, `cmake-build-*`, `out`, `.vs` only in a repo detected as C++, `target` only in a repo detected as Rust. |
| `protect-sensitive-files.sh` | Union: secrets, `.git`, `conan.lock`, `CMakeUserPresets.json`, `Cargo.lock`, Cargo credentials. |
| `pre-edit-format-snapshot.sh`, `post-edit-format.sh` | Dispatch on the file extension: C and C++ files use `clang-format`, `.rs` files use `rustfmt` with the crate's edition. |
| `post-test-summary.sh` | Recognises a CTest run and a `cargo test` run; each keeps its own parser. |
| `inject-compact-context.sh` | Restores the shared rules, then the foundations of each language the repo uses (detected from `CMakeLists.txt` and `Cargo.toml` at the repo root, or the kit lock file). |
| `claude-billing-guard.sh` | Unchanged, plus the engine rule below. |

The merge rule: **what a guard blocks is the union; what a guard lets through is gated by the
detected language.** A block from one language applies in a repo of the other, which costs nothing
(`cargo publish` blocked in a C++ repo) and is what a mixed repo needs. An allowance never spreads:
the Rust kit blocks `rm -rf build` today and must keep blocking it in a Rust-only repo. Language is
detected from `CMakeLists.txt` and `Cargo.toml` at the repo root, or from the kit lock file. Each
gated allowance gets a test case in a repo of each kind.

`eng/test-hooks.sh` becomes one script holding every existing case from both kits (261 cases
before deduplication) plus new cases for the merged behaviour. A case that needs `clang-format` or
`rustfmt` reports **skipped**, with the tool's name, when the tool is absent; skipped cases are
counted and printed, never counted as passed. The five cases failing today are diagnosed first:
each ends as fixed, or as a recorded skip with its cause.

Duplicated references: nine reference files each exist in three C++ skills
(`advanced-cpp-engineering`, `code-reviewer-cpp`, `low-latency-hpc-engineering`), 18 extra copies
in all. They stay as copies, because a skill must be self-contained: the engine's package format
rejects a path outside the package, and a plugin skill cannot rely on a sibling's files.
`kit/manifest.json` declares each group of shared copies, and the structure check fails when the
copies in a group differ, or when two files are identical without being declared.

`kit/manifest.json` lists every shipped file with its owner (`core`, `cpp`, `rust`). The structure
check fails on a file that is not listed or a listed file that is missing. The CLI reads it to
install only what a repo needs.

### Two ways to load the kit

**Copied into a repo (the full install).** `brainiac kit init` puts the kit in the repo's
`.claude/`. Everything works: rules load, `settings.json` asks before any git command, hooks run,
and every path the kit's files name exists.

**As a Claude Code plugin (a companion).** The plugin gives skills, commands, agents and the guard
hooks in every project without copying anything. A plugin cannot carry rules or permission
settings, so three additions make it useful on its own:

- The session-start hook, which today only runs after a compaction, also runs at startup when the
  kit is loaded as a plugin. It injects the shared safety rules and tells the agent where the kit
  is: paths written as `.claude/...` in Brainiac files resolve under the plugin's own directory.
  This makes the existing 1,670 path references work in both modes without rewriting them.
- A hook asks for approval before a git command, which is what `settings.json` does in a copied
  install. This is a stricter guard in plugin mode, never a looser one.
- When the hook finds the kit already copied into the project, the plugin's copy stays silent so
  nothing is injected or asked twice.

The plugin does not load the language rules (`rules/cpp`, `rules/rust`) automatically; the
commands and agents read the rule files they need. The documentation says plainly which mode gives
what. The hook behaviours named here are confirmed against the Claude Code documentation before
they are built; one that cannot be delivered is reported, not approximated.

### The billing rule, stated once

The kits forbid starting paid model usage. The engine implements direct Anthropic and OpenAI
adapters. The single rule:

> An agent working in a repo never starts paid model usage: no API keys in the environment, no
> calls to a provider API, no headless Claude runs. The Brainiac engine calls a provider only when
> the operator runs `brainiac provider live` or `brainiac provider smoke` themselves, with a
> host-owned configuration file and private credential files outside the repo.

`claude-billing-guard.sh` gains one rule that blocks `brainiac provider live` and
`brainiac provider smoke` when an agent runs them, with a test case each way
(`brainiac provider schema` stays allowed). This makes the guard stricter, never looser.

### Stage 1: unified layout, checks and documentation

1. Create the layout; bring the engine over unchanged (`src`, `tests`, `examples`, `schemas`,
   `templates`, Cargo files, toolchain pin).
2. Build the merged kit as described above.
3. `make check` runs, in order: `cargo fmt --check`, Clippy with warnings denied, the locked
   offline build, `cargo test`, the storage probe, `eng/check-kit.sh`, `eng/test-hooks.sh`.
4. CI: the existing macOS job runs `make check`. A second job on Ubuntu runs only the two kit
   scripts, because the hooks must work on Linux too and that job needs no toolchain.
5. Engine code revision. A review of the engine source produces findings ranked by severity. Fixed
   in this project: defects, and maintainability problems whose fix keeps every existing test
   green and changes no schema or recorded contract. Two known candidates: the hand-maintained
   command list duplicated in `src/lib.rs` (help text and JSON), and the long exit-code condition
   in `src/main.rs`. Anything that would change a verified contract is written up as a finding
   for the backlog, not changed.
6. Skill revision, all 35: the rename, repaired cross-references and paths, duplicate removal,
   consistent header fields, every path the text names exists. Factual errors met on the way are
   fixed with the source noted in that skill's review log.
7. Documentation rewrite (next section).

Stage 1 is done when `make check` passes from the new folder and the only skipped hook cases are
those whose tool is not installed.

### Stage 2: the engine and the kit connected

**Kit commands in the CLI.** New subcommands, implemented in Rust, reading the kit from an
explicit directory (`--kit DIR`; packaging the kit inside a released binary belongs to BRC-061):

| Command | Behaviour |
| --- | --- |
| `brainiac kit list --kit DIR` | Prints the kit version and its components by owner, from `manifest.json`. |
| `brainiac kit init --kit DIR --project ROOT --lang cpp\|rust\|both` | For a repo with no kit. Copies core plus the chosen packs into `ROOT/.claude`, merges `settings.json` into an existing one without removing the repo's entries, creates `AGENTS.md` and `CLAUDE.md` from the templates, copies the pointer files, and writes `ROOT/.claude/brainiac/kit.lock.json` (kit version, languages, SHA-256 of every installed file). Refuses when a kit lock already exists. |
| `brainiac kit adopt ...` | For a repo that already has `.claude/` or `AGENTS.md`. Same as `init`, but never replaces an existing file: it inserts only the marked section into `AGENTS.md`, merges settings, and reports every file it left alone. An old hand-copied kit (`braniac-cpp` or `braniac-rust` marker, `.claude/braniac/`) has no lock and no recorded hashes, so it is detected and reported with the manual steps to remove it; it is never modified automatically. |
| `brainiac kit upgrade --kit DIR --project ROOT` | Needs a kit lock. Replaces files whose current hash equals the locked hash, adds new files, removes files the kit dropped if unmodified, and reports files the user changed without touching them. Rewrites the lock. |
| `brainiac kit doctor --project ROOT` | Read-only. Verifies the lock against the files, that every hook `settings.json` names exists and parses, and reports which optional tools (`clang-format`, `rustfmt`, `jq`) are present. Exit code 3 on a problem. |

All of them follow the engine's existing conventions: an explicit root that must be the exact Git
top level, never an ancestor repository; `--json` output with a versioned schema; exit codes 0, 2
and 3; no git command, no network, no install outside `ROOT`. `--dry-run` on the three writing
commands prints the plan and changes nothing. Each command has integration tests against a
temporary repo, including the refusal paths.

**Kit skills in the engine.** Every kit skill gets a `skill.json` in the engine's
`brainiac-skill/v1` format, generated by `eng/gen-skill-manifests.sh` and committed. The skill
headers carry only a name and a description, so the fields the format also needs (languages,
task kinds, roles, requested tools, expected outputs) come from a per-skill table in
`kit/manifest.json`, written by hand once. A manifest names the skill's Markdown files; scripts
and configuration files in a skill stay outside it, as the format requires. `eng/check-kit.sh`
fails when a generated manifest is stale. `make check` runs `brainiac skill check` once per
skill, which keeps every run inside the 1 MiB limit.

One contract change is needed. It is additive and recorded in a new decision record:

- **Provenance.** The loader accepts only `reuse: "original"`. Thirty kit skills are original
  wording written from named sources, and one is adapted from an MIT project. The vocabulary
  gains `adapted`, which requires a `notice` field naming a file in the package (the skill's
  `NOTICE.md`). Existing manifests stay valid.

What this delivers is validation: each kit skill is a well-formed package with a recorded content
identity, so a change to any file is detectable. It does not deliver selection. Loading a kit
skill into a reasoning context needs the selection limits raised or the skills split into
4 KB items, which changes verified M2 behaviour. That is written up as a planned backlog task with
the numbers above, not done here. The existing 12-line native packages under
`examples/skills/native` stay as the fixtures the verified M2 tests use.

**Backlog and decisions.** The work is recorded the way the engine's rules require:

- A decision record for the consolidation: one product, the billing rule, the provenance change,
  and a **kit track** that runs beside the provider milestones. The backlog's execution policy
  orders milestones M0 to M7 and M3 is still open; the kit work does not depend on live providers,
  so the record states that kit-track tasks can be verified while M3 is open.
- New backlog tasks on that track (kit consolidation, kit commands, kit skill packaging, and the
  planned selection task), linked to existing requirements (BR-23 covers skills).
- BRC-072 ("export skills to supported assistant hosts") is left exactly as it is. It generates
  host files from engine skills; this work goes the other way, from kit skills to engine
  packages. The new tasks name it as related.
- `docs/FEATURE_TASKS.md` and `planning/TRACEABILITY.md` are views of `tasks.json` with no
  renderer in the repository. They are edited by hand to match, and a structure check is added
  that fails when a task ID in `tasks.json` is missing from a view.

Stage 2 is done when `make check` passes with the new commands' tests and the skill checks over
both packs.

### Documentation

Written from zero, in plain language, as teaching material. Each document opens by saying who it
is for and what the reader will be able to do after reading it, defines a term before using it,
shows a worked example with real output, and ends by pointing to the next thing to read. Each
fact has one home; other documents link to it.

| File | Content | Replaces |
| --- | --- | --- |
| `README.md` | What Brainiac is, the two surfaces, quick start for each, status | Three READMEs |
| `AGENTS.md`, `CLAUDE.md` | Maintainer rules for engine and kit together | Three `AGENTS.md` |
| `CHANGELOG.md` | 0.5.0 entry, then the three earlier histories under their old names | Two changelogs |
| `THIRD-PARTY-NOTICES.md` | Both kits' notices merged, licence texts reproduced once | Two files |
| `docs/architecture.md` | The whole product: engine components, kit structure, how they connect | `ARCHITECTURE.md` |
| `docs/engine/*.md` | The engine contracts, grouped: authority and policy; snapshots, workspaces and evidence; actions and checks; planning; supervisor, repair, review and completion; providers | 18 contract documents |
| `docs/kit/*.md` | Kit overview, hooks reference, skill catalog, authoring guide, plugin install | Kit READMEs and hook README |
| `docs/guides/*.md` | Use the kit in a repo; run the offline loop; maintain the project | Scattered sections |
| `docs/decisions.md` | ADR-001 to ADR-026, the kit's decision 007, and the new records | `DECISIONS.md` |
| `docs/roadmap.md` | Milestones M0 to M7 and the kit phases in one view; current state | Two roadmaps, `EXECUTION_PLAN.md`, `CONTINUE_WORK.md` |
| `docs/requirements.md` | Product requirements BR-01 to BR-23 | `PRODUCT_REQUIREMENTS.md` |

Kept verbatim, moved only, because they are dated evidence:

- `planning/records/*` (engine verification records) and `planning/tasks.json` history.
- `docs/reviews/cpp/*` and `docs/reviews/rust/*` (per-skill review logs), `source-review.md`.

Each of those folders gets a short index stating that paths inside the records are as they were
on the record's date.

`docs/SOURCE_ANALYSIS.md` and `docs/BLUEPRINT_INTEGRATION.md` describe the internals of the AIDEN
and MAIVEN repositories with file and line links. They are carried over unchanged pending the
user's answer to the third open question below.

## Verification

- `make check` from `braniac-ai/Brainiac` is the single gate for both stages.
- The same gates were run in the old trees before any work, so every later difference is
  explained. The results are under "Baseline today".
- Hook behaviour is preserved by construction: every existing test case from both kits is carried
  into the merged suite before the hooks are merged, so a rule lost in the merge fails a test.
- A file-level audit closes stage 1: every file in the three sources is accounted for in a table
  as moved, merged into a named file, or deliberately dropped with the reason.

## Git and GitHub

- No git command that changes anything runs without the user's explicit request. The design and
  all work are left uncommitted in the working tree for the user to review.
- The first push decides the SHA-256 question. If GitHub refuses it, the repository is recreated
  with the default object format; it has no commits, so nothing is lost. This is the user's call
  at that moment.
- `brainiac/Brainiac`, `brainiac/braniac-cpp` and `brainiac/braniac-rust` are never modified or
  deleted by this work.

## Decisions made by the builder (not by the user)

Each is a call the user can overturn:

1. Single crate at the repository root; no Cargo workspace.
2. One hook set for both languages instead of installing a per-language hook set.
3. Language rules scoped by `paths:` so they load only for that language's files.
4. Commands and agents keep their `cpp-` and `rust-` names and stay as mirrored pairs.
5. Version 0.5.0 for the whole product.
6. Evidence records and review logs are moved, not rewritten.
7. `brainiac kit` reads the kit from `--kit DIR`; embedding it in the binary waits for packaging.
8. The nine shared reference files stay as declared copies in three skills, checked identical.
9. An Ubuntu CI job for the kit scripts.
10. The four Python helper scripts in `low-latency-hpc-engineering/scripts` stay as optional
    tools for the reader; the engine never runs them.
11. Guard merge rule: blocks are unioned, allowances are gated by detected language.
12. Kit skills are validated by the engine in this project; selecting them into a reasoning
    context is a planned task, because it changes verified limits.
13. A kit track in the backlog beside M3; BRC-072 untouched; planning views edited by hand with a
    new consistency check.
14. `kit upgrade` works only from a kit lock; old hand-copied kits are reported, never changed.

## Open questions for the user

Each has a default that applies if it is left unanswered.

1. **How much should the plugin do on its own?** The design makes it a companion (skills,
   commands, agents, guard hooks, safety rules injected at session start, approval before git)
   and makes `brainiac kit init` the full install. The alternative is a plugin that is fully
   equivalent to a copied kit, which needs a second generated tree with rewritten paths and gives
   up "one tree, both uses". Default: companion, as designed.
2. **Do repos carrying the old `braniac-cpp` or `braniac-rust` kits exist?** If they do and
   should be upgraded automatically, the CLI needs hash tables for kit 0.4.1 and 0.3.0 to tell
   changed files from unchanged ones. Default: old installs are detected and reported only.
3. **AIDEN and MAIVEN analysis.** `SOURCE_ANALYSIS.md` and `BLUEPRINT_INTEGRATION.md` describe
   those repositories' internals in detail. Should they stay in a repository on a personal GitHub
   account, be reduced to a short provenance note, or be left out? Default if unanswered: carried
   over unchanged, as they are in the existing repository.
4. **Licence.** None of the three sources has a `LICENSE` file. Should the consolidated
   repository have one, and which? Default if unanswered: none is added.

## Left to the builder

File-by-file ordering, the exact grouping of engine contract documents, the wording of the
rewritten documentation, the JSON schemas of the new `kit` command outputs and the lock file, and
the list of engine review findings fixed versus deferred, each within the limits above.
