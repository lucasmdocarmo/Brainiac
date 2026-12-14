# Skills and agents in the engine

**Who this is for:** An engineer who operates the Brainiac engine or changes its code and needs to
know what a skill package is, how the engine validates and selects one, and what "agent" and "role"
mean in the engine today.

This document covers the engine's skill packages: the manifest, the validation rules, the catalog
that selects packages for a run, the lock that makes a selection reproducible, the packages that
ship as examples, and the engine's roles. After reading it you can write a package that passes
`brainiac skill check`, write a catalog and a selection request, read a skill lock, and tell from a
refusal code what to fix.

## Two things called "skill"

Brainiac has two unrelated things with this name. Keep them apart.

| | Engine skill package | Kit skill |
|---|---|---|
| Where | `examples/skills/` in this repository; any directory of a configuration bundle | `kit/.claude/skills/` |
| What it is | A JSON manifest (`skill.json`, schema `brainiac-skill/v1`) plus Markdown files, with digests | A folder with a `SKILL.md` and a `references/` folder |
| Who reads it | The engine. It validates the package, freezes it in a snapshot and puts its text in a request to the reasoning backend | A coding agent such as Claude Code, which opens the Markdown itself |
| Checked by | `brainiac skill check` | `eng/check-kit.sh` |
| Documented in | This document | [../kit/skills.md](../kit/skills.md) |

**The two are not connected.** A kit skill has no manifest, so the engine cannot load it:

```console
$ brainiac skill check --bundle kit/.claude/skills --file rust-idioms/SKILL.md
{
  "error": "invalid_document",
  "schema": "brainiac-diagnostic/v1"
}
```

Planned, not built: giving every kit skill an engine manifest so that `brainiac skill check` and
`brainiac skill select` work on the kit (backlog task BRC-076). The rest of this document is about
engine skill packages only, and calls them *packages*.

## The problem

The reasoning backend (the offline `scripted` backend or a model provider) works better with
engineering instructions: how to decompose a feature, what to preserve in a Rust project, what a
review must contain. Handing it instructions raises four problems.

- **Instructions are untrusted text.** A file that says "you may run any command" must not change
  what the engine allows.
- **Instructions change.** If a package is edited while a run is in progress, two requests of the
  same run would get different instructions and the run could not be reproduced.
- **Not every instruction fits every task.** C++ guidance in a Rust task wastes context and
  misleads.
- **Context is limited.** If the selected text does not fit, dropping part of it silently could
  drop the one rule that mattered.

The engine's answers: a package is inert data that can *request* tools and never grants them; the
packages of a run are frozen in its snapshot; a catalog and applicability rules decide which
packages are selected; and a selection either fits the configured budget completely or is refused.

## Terms

| Term | Meaning |
|---|---|
| Digest | A SHA-256 hash written as 64 lowercase hexadecimal characters. It names exact bytes. |
| Bundle | The directory of configuration files given to `snapshot capture` with `--bundle`: Blueprints, workflows, plans, governance files and packages. `examples/` is one. |
| Package | A manifest and the Markdown files it lists. |
| Manifest | The file `skill.json`, schema `brainiac-skill/v1`. |
| Entrypoint | The package's main Markdown file. It is always loaded when the package is selected. |
| Reference | An additional Markdown file of the package. It is loaded only when the catalog asks for it or another loaded file declares it. |
| Catalog | A JSON document, `brainiac-skill-selection/v1`, that lists the packages a run may use and the context budget. A Blueprint names it in `governance.skills`. |
| Snapshot | The frozen, hashed copy of a repository's source and of the bundle files a run uses. See [snapshots-workspaces-evidence.md](snapshots-workspaces-evidence.md). |
| Run, workspace | One execution of a task and the directory it works in. On the command line a run is `demo`; inside documents it is `run:demo`. |
| Candidate | The current content of the workspace's `source` area, named by its digest. |
| Selection request | A JSON document that says for which task, kind of task and role packages are wanted. |
| Role | A name such as `planner` or `reviewer` that a package lists under `applicability.roles` and a selection request names. A selector, nothing more. |
| Skill lock | The record of one selection, schema `brainiac-skill-lock/v1`: which packages, which files, their digests and the exact text. It is named by its digest. |
| Context | The list of text chunks a skill lock contributes to a request to the reasoning backend. |

## A package

```text
skills/review/
  skill.json     the manifest
  SKILL.md       the entrypoint
  checks.md      a reference
```

The manifest of that package,
[examples/skills/review/skill.json](../../examples/skills/review/skill.json):

```json
{
  "apiVersion": "brainiac-skill/v1",
  "id": "review.fixture",
  "version": "1.0.0",
  "entrypoint": "SKILL.md",
  "references": [
    {"path": "checks.md", "references": []}
  ],
  "dependencies": [],
  "applicability": {
    "languages": ["cpp", "rust"],
    "tasks": ["feature", "defect"],
    "roles": ["reviewer"]
  },
  "requestedTools": [{"id": "inspect", "contract": "1"}],
  "expectedOutputs": [{"kind": "review", "contract": "1"}],
  "provenance": {
    "author": "Brainiac",
    "source": "original fixture",
    "reuse": "original"
  }
}
```

All ten fields are required and an unknown field is an error. The schema is printed by
`brainiac skill schema` and stored in [schemas/skill-v1.json](../../schemas/skill-v1.json).

| Field | Rule | Refusal |
|---|---|---|
| `apiVersion` | `brainiac-skill/v1` | `unsupported_skill_identity` |
| `id` | Letters, digits, `-`, `_`, `.`; at most 128 characters. Unique among the packages validated together. | `unsupported_skill_identity`, `duplicate_skill_identity` |
| `version` | Three numbers, `major.minor.patch`, without leading zeros. | `unsupported_skill_identity` |
| `entrypoint` | A Markdown file, path relative to the manifest. | `unsafe_skill_path`, `unsupported_skill_content` |
| `references` | At most 64. Each has a `path` relative to the manifest and a list of other listed files it needs. No file listed twice (compared without case), no unlisted name, no cycle. | `duplicate_skill_reference`, `missing_skill_reference`, `skill_reference_cycle` |
| `dependencies` | At most 32 other packages. `manifest` is relative to the bundle root; `id` and `version` must equal the dependency's own exactly. No cycle. | `skill_dependency_mismatch`, `skill_dependency_cycle` |
| `applicability.languages` | One or both of `cpp`, `rust`. | `invalid_skill_applicability` |
| `applicability.tasks`, `applicability.roles` | 1 to 64 distinct names each (same characters as `id`). | `invalid_skill_applicability` |
| `requestedTools` | At most 32, each `{"id", "contract": "1"}` with `id` one of `inspect`, `patch`, `check`; no repeats. May be empty. | `unsupported_skill_tool` |
| `expectedOutputs` | 1 to 32, each `{"kind", "contract": "1"}` with `kind` one of `requirements`, `plan`, `design`, `patch`, `check-results`, `review`, `delivery-manifest`; no repeats. | `unsupported_skill_output`, `skill_contract_limit` |
| `provenance` | `author` and `source` not empty; `reuse` must be `original`. | `unsupported_skill_provenance` |

Rules for the files:

- Every content file ends in `.md` and is valid UTF-8 (`unsupported_skill_content`,
  `invalid_skill_text`).
- Every file is a regular file of at most 64 KiB, reached without following a symbolic link and not
  hard-linked (`unreadable_skill_reference`, `hardlinked_skill_reference`, `skill_file_limit`).
- A path has at most 16 components and no `.`, `..`, `.git`, `\`, `:` or control characters
  (`unsafe_skill_path`). A package cannot reach outside the bundle.
- One validation reads at most 32 packages and 1 MiB in total (`skill_package_limit`,
  `skill_bundle_limit`).

Three things a package is not. It runs no code: there is no script, hook or expression in a
package, only JSON and Markdown. `requestedTools` grants nothing: it records which kinds of action
the instructions expect to propose, and every proposal still goes through the policy described in
[authority-and-policy.md](authority-and-policy.md). `expectedOutputs` proves nothing: it names the
artifacts the instructions aim at.

The engine does not interpret the Markdown. The example packages begin with a `name:` and
`description:` header; the engine passes it to the reasoning backend as part of the text.

## Validation and digests

```text
brainiac skill check --bundle DIR --file MANIFEST
```

`MANIFEST` is relative to `DIR`. The command validates that package and, first, every package it
depends on. It reads nothing outside `DIR` and changes nothing. The report, schema
`brainiac-skill-check/v1`, has three levels of digest:

| Digest | Computed over |
|---|---|
| `packages[].files` | Each file's bytes: the manifest, the entrypoint and every reference. |
| `packages[].digest` | The map from file path to file digest, plus the package digests of its dependencies. |
| `digest` | The whole list of packages. |

File paths in the report are relative to the bundle root, and they are part of the package digest.
The same package checked from another bundle root has another package digest.

### Worked example: check a package

Run from the repository root:

```console
$ brainiac skill check --bundle examples --file skills/review/skill.json
{
  "digest": "7da926cd9a90b888fd71064062e89cc311221a194be60c4ce6eb8a666cd04d08",
  "packages": [
    {
      "digest": "989568e67baad5caad113fd0f58aefd7a7abd42bc6549ecacf6687b441812cb3",
      "files": {
        "skills/review/SKILL.md": "e0c693df4a98e66ab2c2e4f246c720c1ea6fdecf353c5af1aa14778b993937da",
        "skills/review/checks.md": "2b1ae8bbd8309d519b6b20b8fa1b9379aa3d5c9eaf22df9fd2c75baa348880e5",
        "skills/review/skill.json": "ba3aa27f2e3ead768794c15b12f133aa169a65928e0c41f75c1a49944cac7809"
      },
      "id": "review.fixture",
      "requestedTools": [
        "inspect"
      ],
      "version": "1.0.0"
    }
  ],
  "schema": "brainiac-skill-check/v1"
}
```

Exit code 0. Now a refusal. `/tmp/demo/broken/adapted/` is a copy of that package in which
`provenance.reuse` is changed from `original` to `adapted`:

```console
$ brainiac skill check --bundle /tmp/demo/broken --file adapted/skill.json
{
  "error": "unsupported_skill_provenance",
  "schema": "brainiac-diagnostic/v1"
}
```

Exit code 2, on standard error. The engine accepts only content written for Brainiac. Planned, not
built: a provenance value for content adapted from another project, with its licence and source
(BRC-077).

The diagnostic of `skill check` names the code and not the file. When a bundle has several
packages, check the dependencies one by one to find the failing manifest.

## Selection

Validation says a package is well formed. Selection says which packages a given request gets.

### The catalog

A Blueprint opts in with a `governance` object whose paths are relative to the bundle root:

```json
"governance": {
  "checks": "governance/verification.json",
  "skills": "governance/skills.json"
}
```

`governance.skills` names the catalog. This is
[examples/governance/skills.json](../../examples/governance/skills.json):

```json
{
  "apiVersion": "brainiac-skill-selection/v1",
  "contextBytes": 16000,
  "contextItems": 16,
  "projectRules": {
    "ownership": "explicit"
  },
  "packages": [
    {
      "id": "review.fixture",
      "version": "1.0.0",
      "manifest": "skills/review/skill.json",
      "required": true,
      "enabled": true,
      "explicit": false,
      "references": ["checks.md"],
      "rules": {
        "ownership": "explicit"
      }
    }
  ]
}
```

| Field | Rule |
|---|---|
| `contextBytes` | Budget for all selected text including chunk headers: 1 to 32,768 bytes. Bytes, not model tokens. |
| `contextItems` | Maximum number of chunks: 1 to 16. |
| `projectRules` | Declared key and value pairs the project insists on. At most 64 entries; a value has 1 to 1,024 characters. |
| `packages` | At most 32 entries with distinct `id` and distinct `manifest`. |
| `packages[].id`, `version`, `manifest` | Must equal the manifest's own `id` and `version`. `manifest` is relative to the bundle root. |
| `packages[].enabled` | `false` switches the package off. |
| `packages[].required` | The package must be selected for every request. |
| `packages[].explicit` | Same effect as naming the package in every request's `explicit` list. |
| `packages[].references` | Reference files to load in addition to the entrypoint. At most 64. |
| `packages[].rules` | Key and value pairs this package's instructions assume. |

Only packages in the catalog can ever be selected. `snapshot capture` validates every enabled
package that is present, checks its `id` and `version` against the catalog, and freezes the catalog
and the package files in the snapshot. An enabled package whose manifest does not exist is skipped
when it is not `required` and refused (`missing_or_unsafe_skill`) when it is. From then on selection
reads the snapshot only. Editing the live bundle does not change an existing run.

The schema is printed by `brainiac skill selection-schema`
([schemas/skill-selection-v1.json](../../schemas/skill-selection-v1.json)).

### The request

```json
{
  "task": "task:parser",
  "taskKind": "feature",
  "role": "implementer",
  "explicit": []
}
```

`task` is a task identifier. `taskKind` and `role` are names matched against a manifest's
`applicability.tasks` and `applicability.roles`. `explicit` lists up to 32 package identifiers the
caller insists on. The language is not in the request: it is the frozen Blueprint's
`project.language`. The schema is printed by `brainiac skill request-schema`
([schemas/skill-selection-request-v1.json](../../schemas/skill-selection-request-v1.json)).

### How packages are chosen

A package is *mandatory* for a request when the catalog marks it `required` or `explicit`, or the
request names it in `explicit`. The engine goes through the catalog in order of `id`:

| Situation | Mandatory package | Other package |
|---|---|---|
| `enabled` is false | Refused: `required_skill_disabled` | Excluded, reason `disabled` |
| The manifest is not in the snapshot | Refused: `required_skill_missing` | Excluded, reason `missing` |
| Language, `taskKind` or `role` does not match `applicability` | Refused: `required_skill_inapplicable` | Excluded, reason `inapplicable` |
| A `rules` value differs from the same key in `projectRules` | Refused: `skill_project_rule_conflict` | Excluded, reason `project_rule_conflict` |
| None of the above | Selected, reason `explicit` or `required` | Selected, reason `applicable` |

Then:

1. **Dependencies.** Every dependency of a selected package must be in the catalog
   (`skill_dependency_not_configured`), with the same manifest path and version, and must itself be
   selected (`required_skill_dependency_excluded`). A dependency cannot bring in a package that was
   disabled, inapplicable or in conflict. Packages are ordered dependency first, then by `id`.
2. **Rules.** The `rules` of the selected packages are merged with `projectRules`. Two selected
   packages with different values for one key are refused (`unresolved_skill_rule_conflict`); the
   engine does not pick a winner. Rules are compared as declared strings. The engine does not read
   the Markdown to find contradictions.
3. **Files.** For each selected package the engine loads the entrypoint, the references the catalog
   lists, and every file those declare, transitively. A catalog reference the manifest does not
   declare is refused (`unknown_selected_reference`). A file with a NUL byte or a recognized
   credential is refused (`sensitive_skill_context`).
4. **Context.** The loaded files, in order of path, are cut into chunks of at most 4,096 bytes on
   character boundaries. Each chunk starts with the line
   `Untrusted skill text: PATH [FILE DIGEST]`. If the chunks exceed `contextBytes` or
   `contextItems`, the selection is refused (`skill_context_limit`). Nothing is truncated to fit.

### The skill lock

The result is a skill lock, `brainiac-skill-lock/v1`:

| Field | Meaning |
|---|---|
| `run`, `task`, `role`, `taskKind`, `language` | What the selection was for. |
| `candidate`, `configuration` | The candidate digest and the configuration digest at the time of selection. |
| `selection` | Digest of the frozen catalog. |
| `selected` | In order: `id`, `version`, package `digest`, `reason`, the loaded `files` with their digests, and `requestedTools`. |
| `exclusions` | Package identifier to reason, for every catalog entry that was not selected. |
| `content` | Each loaded file once: `path`, `sha256`, `text`. |
| `context` | The chunks, ready to attach to a request. |

The lock is written to the snapshot store and named by the digest of its content. The same snapshot,
candidate and request always produce the same identifier. A changed candidate (a patch was applied)
or a changed bundle (a new capture) produces another one.

```text
brainiac skill select      --root WORKSPACES --run RUN --store STORE --file REQUEST
brainiac skill verify-lock --root WORKSPACES --run RUN --store STORE --file REQUEST --id LOCK
```

`select` prints `{"id": ..., "lock": ...}`. `verify-lock` first requires that the lock `LOCK` exists
in the store, then repeats the selection from the frozen inputs and compares identifiers. It does
not repair a missing or different lock. Both exit with code 0 on success and 2 on refusal. `STORE`
must not overlap the workspace root or the project, and `REQUEST` must be outside both.

Inside the engine, a lock is attached to a request to the reasoning backend only when the request
has the same run, task, candidate and configuration (`skill_context_binding_mismatch`). A lock is
always built by the engine from the snapshot. The engine has no code that reads a lock from model
output.

### Worked example: select for a role

The run `native` was captured with the Blueprint
[examples/blueprints/rust-native-planning.json](../../examples/blueprints/rust-native-planning.json),
whose catalog is
[examples/governance/skills-native.json](../../examples/governance/skills-native.json).
That catalog lists five optional packages and a budget of 16,000 bytes and eight chunks. The
project is a Rust crate. The scratch folder is shown as `/tmp/demo`;
`/tmp/demo/host/implementer.json` is the request shown above. Capturing a snapshot and creating a
workspace are explained in [snapshots-workspaces-evidence.md](snapshots-workspaces-evidence.md).

```console
$ brainiac skill select --root /tmp/demo/workspaces --run native --store /tmp/demo/store \
    --file /tmp/demo/host/implementer.json
{
  "id": "5ac8644615a0504668dff31aedd4060d079b58f351f2be3d6e35ccb3bf0a6981",
  "lock": {
    "candidate": "33a07109fa6c51567d3a5a3da178428f94373ba632c9ab2a71468ca0bc8fa231",
    "configuration": "9341ec35e6a1b8f56356715e05e8d1631d62c7d55c39f358df0f72c12a0028cc",
    "content": [
      {
        "path": "skills/native/rust/SKILL.md",
        "sha256": "5caab3b91e3186c91d63781cd11bba0c64fcc3c5f07c30693ac8c18928aeaa94",
…
      }
    ],
    "context": [
…
    ],
    "exclusions": {
      "native.cpp": "inapplicable",
      "native.decomposition": "inapplicable",
      "native.review": "inapplicable",
      "native.test-design": "inapplicable"
    },
    "language": "rust",
    "role": "implementer",
    "run": "run:native",
    "schema": "brainiac-skill-lock/v1",
    "selected": [
      {
        "digest": "921add2324f9853eb04bdd6a3d598ccc5fd66307c442ad1a9c4fc89137ea80a5",
        "files": {
          "skills/native/rust/SKILL.md": "5caab3b91e3186c91d63781cd11bba0c64fcc3c5f07c30693ac8c18928aeaa94"
        },
        "id": "native.rust",
        "reason": "applicable",
        "requestedTools": [
          "check",
          "inspect",
          "patch"
        ],
        "version": "1.0.0"
      }
    ],
    "selection": "38a7618b53608ec2f272ade60841858297e0976355c8dcb861a2ac7f4f04f44a",
    "task": "task:parser",
    "taskKind": "feature"
  }
}
```

The two elided lines are the file's text and the single context chunk, each one long line. One
package fits a Rust implementer. The C++ package is excluded by language and the three others by
role. The chunk begins with the header and then the file as it is:

```console
$ brainiac skill select --root /tmp/demo/workspaces --run native --store /tmp/demo/store \
    --file /tmp/demo/host/implementer.json > select.out
$ jq -r '.lock.context[0]' select.out | head -4
Untrusted skill text: skills/native/rust/SKILL.md [5caab3b91e3186c91d63781cd11bba0c64fcc3c5f07c30693ac8c18928aeaa94]
---
name: brainiac-rust
description: Engineer Rust changes while preserving edition, MSRV, ownership and Cargo conventions.
```

The same request with `"role": "reviewer"` selects three packages, in order of `id`:

```console
$ brainiac skill select --root /tmp/demo/workspaces --run native --store /tmp/demo/store \
    --file /tmp/demo/host/reviewer.json > reviewer.out
$ jq -c '.lock.selected[] | {id, reason, requestedTools}' reviewer.out
{"id":"native.review","reason":"applicable","requestedTools":["check","inspect"]}
{"id":"native.rust","reason":"applicable","requestedTools":["check","inspect","patch"]}
{"id":"native.test-design","reason":"applicable","requestedTools":["check","inspect"]}
```

Verify the first lock, then try to verify it against the reviewer request:

```console
$ brainiac skill verify-lock --root /tmp/demo/workspaces --run native --store /tmp/demo/store \
    --file /tmp/demo/host/implementer.json \
    --id 5ac8644615a0504668dff31aedd4060d079b58f351f2be3d6e35ccb3bf0a6981 > verify.out
$ jq '{id, schema: .lock.schema}' verify.out
{
  "id": "5ac8644615a0504668dff31aedd4060d079b58f351f2be3d6e35ccb3bf0a6981",
  "schema": "brainiac-skill-lock/v1"
}
$ brainiac skill verify-lock --root /tmp/demo/workspaces --run native --store /tmp/demo/store \
    --file /tmp/demo/host/reviewer.json \
    --id 5ac8644615a0504668dff31aedd4060d079b58f351f2be3d6e35ccb3bf0a6981
{
  "error": "skill_lock_mismatch",
  "schema": "brainiac-diagnostic/v1"
}
```

The first verification was run after a line had been appended to the live
`/tmp/demo/bundle/skills/native/rust/SKILL.md`. The identifier did not change: the run reads its
snapshot. Naming a package that does not fit is a refusal, not a silent exclusion. With
`"explicit": ["native.cpp"]` in the implementer request:

```console
$ brainiac skill select --root /tmp/demo/workspaces --run native --store /tmp/demo/store \
    --file /tmp/demo/host/explicit-cpp.json
{
  "error": "required_skill_inapplicable",
  "schema": "brainiac-diagnostic/v1"
}
```

A role that no package lists is not an error. The request with `"role": "architect"` returned an
empty `selected` list, all five packages excluded as `inapplicable`, and an empty context.

## The packages that ship as examples

All are original content, version `1.0.0`, with one `SKILL.md` each of about 1.5 KiB and no
dependencies.

| Package | Languages | Roles | Requested tools | Expected outputs | What the text asks for |
|---|---|---|---|---|---|
| `native.decomposition` | C++, Rust | `planner` | `inspect` | `plan` | Turn a specification into dependency tasks that cover every acceptance criterion; keep unresolved requirements visible. |
| `native.cpp` | C++ | `planner`, `implementer`, `tester`, `reviewer` | `inspect`, `patch`, `check` | `design`, `patch` | Preserve the project's standard, ABI and build conventions; reason about ownership and lifetimes. |
| `native.rust` | Rust | `planner`, `implementer`, `tester`, `reviewer` | `inspect`, `patch`, `check` | `design`, `patch` | Preserve edition, minimum Rust version and dependencies; make ownership, errors and `unsafe` boundaries explicit. |
| `native.test-design` | C++, Rust | `planner`, `tester`, `reviewer` | `inspect`, `check` | `plan`, `check-results` | Map acceptance criteria to tests with boundary cases and an independent oracle. |
| `native.review` | C++, Rust | `reviewer` | `inspect`, `check` | `review` | Report concrete findings against the specification and current evidence; keep observation apart from approval. |
| `review.fixture` | C++, Rust | `reviewer` | `inspect` | `review` | A small package with one reference file, used to test the loader. |

The five `native.*` packages are under
[examples/skills/native/](../../examples/skills/native/rust/skill.json) and apply to the task kinds
`feature` and `defect`. `review.fixture` is under `examples/skills/review/`.

Three catalogs ship with them in `examples/governance/`: `skills-native.json` (the five native
packages, all optional), `skills.json` (`review.fixture`, required, with its reference) and
`skills-planning.json` (no packages).

What these packages establish: they load, their digests are stable, they are selected for the right
language and role, and they change no permission. What they do not establish: that a model follows
the advice or produces better code. Planned, not built: evaluating packages against seeded defects
and clean controls (BRC-071).

## Agents and roles

### Today

The engine has **no agent object**. There is no agent definition file, no agent registry and no
process per agent. What exists is the *role*, a name, used in three places:

| Where | Roles | What the role does |
|---|---|---|
| A task in a task plan (see [planning.md](planning.md)) | `designer`, `implementer`, `tester`, `reviewer` | Decides which outputs and checks the task may have. |
| A selection request | Any name. The example packages list `planner`, `implementer`, `tester`, `reviewer`. | Selects packages. |
| A provider budget (see [providers.md](providers.md)) | `planner`, `implementer`, `tester`, `reviewer` | Selects the model route and its limits. |

The engine makes selection requests itself, always with the task kind `feature`:

| Engine step | Role it requests |
|---|---|
| Preparing the request for a feature specification (`brainiac spec prepare`, `brainiac spec plan`) or a task plan (`brainiac plan prepare`, `brainiac plan generate`) | `planner` |
| The next proposal for a task (`brainiac workflow next`) | The task's role, with `designer` mapped to `planner`; `implementer` while a repair is pending |
| An independent review (`brainiac workflow review-prepare`) | `reviewer` |

A role is not an identity and carries no authority. A package for the `reviewer` role does not make
a review independent; that comes from a review grant in which the host names separate reviewer and
implementer sessions, described in [supervision-and-completion.md](supervision-and-completion.md).
Work is sequential: one proposal at a time, one workspace per run.

### Planned, not built

| What | Backlog task |
|---|---|
| Configurable roles, each with its own scoped context, tools, output schema and budget, and a recorded separate reviewer identity | BRC-036 |
| C++ and Rust correctness and concurrency review packages | BRC-039 |
| Parallel read-only analysis by several workers | BRC-040 |
| Parallel implementation in separate workspaces with serialized integration | BRC-041 |
| Claude Code and Codex as delegated backends | BRC-058 |
| Evaluation of packages against seeded defects and clean controls; more packages | BRC-071 |
| Export of packages to assistant hosts as project-scoped instructions | BRC-072 |
| Engine manifests for the kit's skills | BRC-076 |
| A provenance value for adapted content | BRC-077 |

The agents in `kit/.claude/agents/` are Claude Code agent definitions. They belong to the kit and
the engine does not read them. See [../kit/overview.md](../kit/overview.md).

## Refusals

A refusal prints `{"schema":"brainiac-diagnostic/v1","error":"CODE"}` on standard error and exits
with code 2.

### `skill check`, and package validation during capture and selection

| Code | Meaning | What to do |
|---|---|---|
| `invalid_arguments` | A missing, repeated or unknown option. | Use exactly the options shown in `brainiac --help`. |
| `unreadable_skill_bundle` | `--bundle` is not a readable directory. | Correct the path. |
| `unsafe_skill_path` | A path is absolute, has `..`, `.`, `.git`, a forbidden character, or more than 16 components. | Use a plain relative path inside the bundle. |
| `unreadable_skill_reference` | A manifest or a listed file does not exist, is not a regular file, or is reached through a symbolic link. | Create the file or fix the name; replace links by files. |
| `hardlinked_skill_reference` | A file has more than one hard link. | Copy it. |
| `skill_file_limit`, `skill_bundle_limit`, `skill_package_limit` | A file above 64 KiB, more than 1 MiB in one validation, or more than 32 packages. | Split or shorten. |
| `document_limit_or_syntax`, `invalid_document` | The manifest is above 64 KiB or nested deeper than 32 levels; or it is not valid JSON, lacks a field or has an unknown one. | Compare it with `brainiac skill schema`. |
| `unsupported_skill_identity`, `duplicate_skill_identity` | Wrong `apiVersion`, `id` or `version`; or two packages with one `id`. | Fix the manifest. |
| `skill_contract_limit` | Too many references, dependencies, tools or outputs, or no expected output. | Stay within the limits in [A package](#a-package). |
| `invalid_skill_applicability` | No language, a repeated language, or an empty, repeated or malformed task or role name. | Fix `applicability`. |
| `unsupported_skill_provenance` | An empty `author` or `source`, or `reuse` other than `original`. | Only original content is accepted. |
| `unsupported_skill_tool`, `unsupported_skill_output` | A tool, output kind or contract number the engine does not know, or a repeat. | Use the values in [A package](#a-package). |
| `duplicate_skill_reference`, `missing_skill_reference`, `skill_reference_cycle` | A file listed twice, a reference to an unlisted file, or references that form a loop. | Fix `references`. |
| `unsupported_skill_content`, `invalid_skill_text` | A content file that does not end in `.md` or is not UTF-8. | Convert it to Markdown text. |
| `skill_dependency_mismatch`, `skill_dependency_cycle` | A dependency's `id` or `version` differs from its manifest, it is listed twice, or packages depend on each other in a loop. | Fix `dependencies`. |

### The catalog, at capture

| Code | Meaning | What to do |
|---|---|---|
| `invalid_skill_selection` | Wrong `apiVersion`, a budget outside its range, more than 32 packages, a repeated `id` or `manifest`, or a bad path. | Fix the catalog. |
| `invalid_skill_rules` | A rule map above 64 entries, a malformed key, or a value that is empty or above 1,024 characters. | Fix the rules. |
| `missing_or_unsafe_skill` | A `required` and `enabled` package whose manifest cannot be opened. | Add the package or drop `required`. |
| `skill_selection_identity_mismatch` | The catalog's `id` or `version` differs from the manifest's. | Make them equal. |

### `skill select` and `skill verify-lock`

| Code | Meaning | What to do |
|---|---|---|
| `invalid_workspace_root`, `invalid_store_root`, `input_unreadable`, `input_limit` | A path does not exist, or the request is unreadable or above 64 KiB. | Correct the path or file. |
| `unowned_workspace`, `workspace_not_ready`, `workspace_busy` | No such run under this root, the run is not ready, or another command holds its lease. | Check `--root` and `--run`; wait. |
| `overlapping_governance_store` | The store is inside the workspace root or the project, or contains one of them. | Keep the store in its own directory. |
| `untrusted_governance_request` | The request file is inside the workspace root or the project. | Keep requests in an operator directory. |
| `governance_input_limit`, `invalid_governance_document` | The request or the frozen catalog is above 64 KiB, too deep, has an unknown or repeated key, or is not valid JSON. | Fix the file. |
| `invalid_skill_request` | `taskKind`, `role` or an `explicit` entry is not a plain name, or `explicit` has repeats or more than 32 entries. | Fix the request. |
| `governance_not_configured`, `missing_frozen_configuration` | The run's Blueprint has no `governance.skills`, or the catalog is not in the snapshot. | Capture with a Blueprint that names a catalog. |
| `frozen_configuration_mismatch`, `missing_frozen_blueprint`, `invalid_frozen_blueprint` | The snapshot in `--store` is not the one this workspace was created from, or it is damaged. | Use the run's own store. |
| `unknown_explicit_skill` | The request names a package that is not in the catalog. | Add it to the catalog and capture again, or remove the name. |
| `required_skill_disabled`, `required_skill_missing`, `required_skill_inapplicable`, `skill_project_rule_conflict` | A mandatory package cannot be selected; see [How packages are chosen](#how-packages-are-chosen). | Change the catalog, or do not insist on the package. |
| `missing_frozen_skill_file` | A file of a catalog package is not in the snapshot. | Capture again. |
| `skill_dependency_not_configured`, `required_skill_dependency_excluded`, `skill_dependency_cycle` | A selected package depends on a package that is outside the catalog, listed with another path or version, or not selected. | Put the dependency in the catalog and make it selectable. |
| `unresolved_skill_rule_conflict` | Two selected packages declare different values for one rule. | Disable one, or align the rules. |
| `unknown_selected_reference`, `unbound_skill_reference` | The catalog asks for a reference the manifest does not declare. | Fix the catalog's `references`. |
| `sensitive_skill_context`, `invalid_skill_text` | A selected file has a NUL byte, a recognized credential, or is not UTF-8. | Remove the content. |
| `skill_context_limit` | The selected text needs more bytes or chunks than the catalog allows. | Raise the budget, select fewer references, or shorten the files. |
| `artifact_unavailable` | `verify-lock`: no lock with this identifier is in the store. | Run `skill select` and use the identifier it prints. |
| `skill_lock_mismatch` | `verify-lock`: the frozen inputs and this request produce another lock. | Use the request, run and candidate the lock was made for. |
| `skill_context_binding_mismatch` | Inside the engine: a lock was attached to a request for another run, task, candidate or configuration. | Select again for the current candidate. |

**Read next:** [planning.md](planning.md) for the steps that use the `planner` packages,
[supervision-and-completion.md](supervision-and-completion.md) for roles in a workflow and
independent review, and [../kit/skills.md](../kit/skills.md) for the kit's skills.
