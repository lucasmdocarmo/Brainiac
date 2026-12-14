# Governance examples

**Who this is for:** someone who wants a run to be held to a fixed set of required checks and a
fixed set of skills, and wants to see how the engine freezes and evaluates both.

This folder holds a verification profile, three skill catalogs and two request files. This page
explains what "governance" means for a run, shows which Blueprint uses which file, and runs the
three commands that read them: `skill check`, `skill select` and `verify evaluate`.

## Terms

| Term | Meaning |
|---|---|
| Governance | The two things a Blueprint can fix for a run besides its workflow: which checks are required, and which skills may be loaded. A Blueprint names them under `governance`. |
| Verification profile | A document (`brainiac-verification-profile/v1`) that maps each requirement to the checks that must pass for it, and names the toolchain those checks must run with. |
| Check | A build or test run through the project's own tool, or a gate such as `review` or `requirement-coverage`. |
| Skill package | A folder with a manifest (`skill.json`, `brainiac-skill/v1`) and Markdown files: instructions for one kind of task and role. |
| Skill catalog | A document (`brainiac-skill-selection/v1`) that lists the skill packages a run may use, with exact versions, and the size of the context they may fill. |
| Skill lock | The stored result of a selection (`brainiac-skill-lock/v1`): the packages chosen for one task, with a digest per file. |
| Snapshot | The frozen copy of the selected source files and the bundle. Governance files are frozen into it. |
| Journal | The directory with the database that records every attempt. Check results are read from it. |

## Why governance is frozen

Rules that can change while they are being applied are not rules. If the list of required checks
lived in a file that a patch could edit, a run could pass by deleting a check. If skill text could
change between two tasks, two runs could not be compared.

So `snapshot capture` copies the verification profile, the catalog and every skill file the
catalog names into the snapshot. From then on `skill select` and `verify evaluate` read the
snapshot's copy. Editing the files in the bundle afterwards changes nothing for a run that already
exists.

## The files

| File | What it is | Named by |
|---|---|---|
| `verification.json` | A verification profile: requirement `REQ-001` needs the checks `build` and `behavior-tests`; `benchmark` is optional. Its `toolchain` is 64 zeros: a placeholder for the digest of your reviewed toolchain file. | `blueprints/rust-governed-feature.json` (`governance.checks`) |
| `skills.json` | A catalog with one package, `review.fixture` 1.0.0, from `skills/review/`. | `blueprints/rust-governed-feature.json` (`governance.skills`) |
| `skills-native.json` | A catalog with the five native packages from `skills/native/`. | `blueprints/rust-native-planning.json`, `blueprints/cpp-native-planning.json` |
| `skills-planning.json` | An empty catalog: a run with no skills. | `blueprints/rust-specification.json` |
| `select-review.json` | A selection request: task `task:review`, kind `feature`, role `reviewer`, with `review.fixture` asked for explicitly. | `skill select --file`, `skill verify-lock --file` |
| `evaluate.json` | An evaluation request: which recorded action stands for which check (`build` is `action:rust-build`, `behavior-tests` is `action:rust-test`). | `verify evaluate --file` |

The action ids in `evaluate.json` are the ones in `examples/checks/rust-build.json` and
`rust-test.json`.

## Try it

**1. Validate a skill package.** This needs no run. From the repository root:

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

The package has one digest, computed from the digests of its files and of the packages it depends
on. Change a byte of any file and the package digest changes. `requestedTools` is what the skill
would like to use. It is a request: the list grants nothing.

**2. Select skills for a task.** This needs a run whose snapshot was captured with the governed
Blueprint. The outputs below come from a run named `governed`: a copy of the whole `examples`
bundle and a copy of `examples/targets/rust`, captured with
`--file blueprints/rust-governed-feature.json`. `/tmp/demo` stands for the folder that holds them.
The capture counted the governance and skill files as configuration:

```console
$ brainiac snapshot capture --project /tmp/demo/project --bundle /tmp/demo/bundle \
    --file blueprints/rust-governed-feature.json --plan plans/feature.json \
    --policy policies/source.json --store /tmp/demo/gov-store
{
  "configurationFiles": 9,
  "configurationSha256": "b5486e74f25b7a9b318714c654055d89c72e4ebafd38e253ea1564359f10a836",
  "exclusions": [],
  "id": "092536efd5074ef3d6e5463f75da3758ab5e1088058381d3e2e51566f384170b",
  "schema": "brainiac-snapshot-receipt/v1",
  "sourceFiles": 5,
  "sourceSha256": "ea45254c1b15a04625f258f72abf71f338e4ec0e146530d7fa89e123b6a09427"
}
```

After `workspace create` for the run, with `select-review.json` copied to `/tmp/demo/host`:

```console
$ brainiac skill select --root /tmp/demo/work --run governed --store /tmp/demo/gov-store \
    --file /tmp/demo/host/select-review.json
{
  "id": "8e5afd49b3d84bc520fc1c416dca601de5ef3bad33b4bc79ef298747d9732401",
  "lock": {
    "candidate": "b51dbf477966ca19bbfddc1c43c22ebb9bc79300db197debcbbe9574f0effaf4",
    "configuration": "b5486e74f25b7a9b318714c654055d89c72e4ebafd38e253ea1564359f10a836",
    …
    "exclusions": {},
    "language": "rust",
    "role": "reviewer",
    "run": "run:governed",
    "schema": "brainiac-skill-lock/v1",
    "selected": [
      {
        "digest": "989568e67baad5caad113fd0f58aefd7a7abd42bc6549ecacf6687b441812cb3",
        "files": {
          "skills/review/SKILL.md": "e0c693df4a98e66ab2c2e4f246c720c1ea6fdecf353c5af1aa14778b993937da",
          "skills/review/checks.md": "2b1ae8bbd8309d519b6b20b8fa1b9379aa3d5c9eaf22df9fd2c75baa348880e5"
        },
        "id": "review.fixture",
        "reason": "explicit",
        "requestedTools": [
          "inspect"
        ],
        "version": "1.0.0"
      }
    ],
    "selection": "281040f94a0f02e0a18e8bc0751e2ecbaf7f56417493ec1cd9fb0c4906579650",
    "task": "task:review",
    "taskKind": "feature"
  }
}
```

The lines left out hold the text of the two Markdown files. Each piece of text is delivered with
the prefix `Untrusted skill text:` and its digest, so a model receives it as data. `"reason":
"explicit"` says why the package was chosen: the request named it. The lock is bound to the run's
candidate and configuration, and `id` is its digest in the store. `skill verify-lock` with the
same request and `--id` recomputes the selection and compares it.

**3. Evaluate the required checks.** With `evaluate.json` copied to `/tmp/demo/host` and an empty
journal directory:

```console
$ brainiac verify evaluate --root /tmp/demo/work --run governed --store /tmp/demo/gov-store \
    --journal /tmp/demo/gov-journal --file /tmp/demo/host/evaluate.json
{
  "id": "718d347f3e61a324c493aa57122ab5382aae284b8668af8d8340e2a5e7c3bcb9",
  "report": {
    "candidate": "b51dbf477966ca19bbfddc1c43c22ebb9bc79300db197debcbbe9574f0effaf4",
    "changedPaths": [],
    "checks": [
      {
        "evidence": null,
        "id": "behavior-tests",
        "reason": "action_not_recorded",
        "required": true,
        "requirements": [
          "REQ-001"
        ],
        "status": "missing"
      },
      {
        "evidence": null,
        "id": "benchmark",
        "reason": "check_adapter_not_implemented",
        "required": false,
        "requirements": [],
        "status": "unsupported"
      },
      {
        "evidence": null,
        "id": "build",
        "reason": "action_not_recorded",
        "required": true,
        "requirements": [
          "REQ-001"
        ],
        "status": "missing"
      },
      {
        "evidence": null,
        "id": "requirement-coverage",
        "reason": "coverage_workflow_missing",
        "required": true,
        "requirements": [],
        "status": "missing"
      },
      {
        "evidence": null,
        "id": "review",
        "reason": "review_missing",
        "required": true,
        "requirements": [],
        "status": "missing"
      }
    ],
    "checksSatisfied": false,
    "configuration": "b5486e74f25b7a9b318714c654055d89c72e4ebafd38e253ea1564359f10a836",
    "profile": "8c8ea7f2a5466f67b140a8b4b2bd9be80742c4d9b7112aa5685558d2c9a9c81e",
    "request": "1d15fe4cf22fae6f6b69827f770f40b67baab9010b4fc2738226902a29171f25",
    "run": "run:governed",
    "schema": "brainiac-verification-report/v1"
  }
}
$ echo $?
3
```

Nothing has run in this workspace, and the report says exactly that. `build` and
`behavior-tests` are `missing` because no such action is in the journal. `review` and
`requirement-coverage` are `missing` because no workflow has recorded them. `benchmark` is
`unsupported`, and since the profile lists it as optional it is not `required`.
`"checksSatisfied": false` gives exit code 3: the command worked and the answer is no.

A check counts only when the journal holds a matching result for the same candidate,
configuration and toolchain. Nobody can type a pass into a file.

## What can go wrong

**The request names a skill the catalog does not have.** Here `select-review.json` was changed to
ask for `native.rust`, which is not in `skills.json`:

```console
$ brainiac skill select --root /tmp/demo/work --run governed --store /tmp/demo/gov-store \
    --file /tmp/demo/host/select-missing.json
{
  "error": "unknown_explicit_skill",
  "schema": "brainiac-diagnostic/v1"
}
```

| Code | Exit | Cause | What to do |
|---|---|---|---|
| `unknown_explicit_skill` | 2 | The request asks for a package that is not in the run's frozen catalog. | Ask for a package of the catalog, or capture a new snapshot with a catalog that has it. |
| `skill_context_limit` | 2 | The chosen packages do not fit the catalog's `contextBytes` or `contextItems`. | Select fewer packages or references. The limits themselves cannot exceed 32768 bytes and 16 items. |
| `skill_lock_mismatch` | 2 | `skill verify-lock` recomputed the selection and it differs from the stored lock. | The request or the run changed. Select again. |
| `overlapping_governance_store` | 2 | The store is inside the target repository or the folder that holds the workspaces, or the other way round. | Keep them apart. |
| `untrusted_governance_request` | 2 | The request file is inside the target repository or the folder that holds the workspaces. | Keep the operator's files outside both. |
| `governance_not_configured` | 2 | The run's Blueprint names no verification profile (`governance.checks` is absent or `null`). | Capture with a Blueprint that names one. |
| `checksSatisfied: false` | 3 | At least one required check has a status other than `passed` or `not_applicable`, for example `missing`, `stale`, `unsupported` or `outcome_unknown`. | Run the checks on the current candidate, then evaluate again. |

## What these files do not show

`review.fixture` exists to test the loader. It is not an engineering skill. The five packages under
`skills/native/` are the ones written for real tasks. The kit's 35 skills are a separate set and
are not engine packages: giving them manifests is planned, not built (BRC-076).

**Read next:** [skills and agents](../../docs/engine/skills-and-agents.md) for packages, catalogs
and selection rules, and [actions and checks](../../docs/engine/actions-and-checks.md) for
verification profiles and how a check result is recorded.
