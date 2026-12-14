# Planning: from a request to a specification and a task plan

**Who this is for:** engineers who operate or extend the Brainiac engine and need to know how a
feature request becomes a checked specification and then a checked task plan, and how tests do this
without a model.

This document covers the reasoning request, the scripted reasoning backend, the `spec` commands,
the `plan` commands and the `context` commands. After reading it you can write a feature input, bind
a script to a prepared request, produce a specification and a task plan in a scratch workspace, and
read every refusal the engine returns on the way.

## Terms

| Term | Meaning |
|---|---|
| Digest | 64 lowercase hexadecimal characters: the SHA-256 of some bytes. Store ids, snapshot ids and request identities are digests. |
| Store | A directory of immutable files. Each file is named by the digest of its bytes. |
| Snapshot | An archive in the store that holds the selected project files and the configuration files they were captured with. `snapshot capture` creates it. |
| Blueprint | The JSON project configuration frozen into the snapshot. It names the language, the required checks, the wall-time limit and the repair limit. |
| Workspace | A per-run copy of the snapshot under `<root>/<run>/` with `source`, `build` and `scratch` areas. `workspace create` creates it. |
| Run | The name given to `workspace create --run`. In requests it appears as `run:<name>`. |
| Candidate | The current content of the workspace `source` area. The candidate digest changes when any source file changes. |
| Configuration digest | The digest of the frozen configuration bundle (`configurationSha256` in the snapshot receipt). |
| Reasoning request | The exact question sent to a reasoning backend: `brainiac-reasoning-request/v1`. |
| Request digest | The SHA-256 of a reasoning request in canonical form. It identifies one question. |
| Reasoning backend | The component that answers a reasoning request with raw bytes. It has no tools and no authority. |
| Script | A file of prepared answers, each bound to one request digest: `brainiac-script/v1`. |
| Draft | An answer from a backend. It is untrusted until the engine validates it. |
| Operator | The person who writes the feature input and owns the host files. |
| Skill lock | The stored record of which skill texts were selected for a request. See [skills-and-agents.md](skills-and-agents.md). |

Typed ids have the form `<prefix>:<suffix>`. The prefixes used here are `spec`, `project`, `task`,
`plan`, `requirement` and `run`. The suffix has 1 to 64 characters from `A-Z a-z 0-9 _ -`. Plain
names (need ids, acceptance ids, check ids, skill ids) have 1 to 128 characters from
`A-Z a-z 0-9 - _ .`.

## The pipeline

```text
feature input ──► spec prepare ──► reasoning request (purpose specify) ──► backend ──► draft
                                                                                        │
                    specification result (status draft) ◄── spec plan validates ◄───────┘
                              │
plan input (names the result) ▼
              ──► plan prepare ──► reasoning request (purpose plan) ──► backend ──► draft
                                                                                      │
                    task plan result (status draft) ◄── plan generate validates ◄─────┘
                              │
                              ▼
                    workflow start --plan <result id>   (see supervision-and-completion.md)
```

A model can write plausible text that drops a requirement, invents a decision the operator never
made, or orders a review before the tests. The engine therefore never accepts model output as a
plan. The host builds the question, the backend proposes, and the engine checks the proposal
against the question. A proposal that fails a check produces a report and no specification or plan.

## Reasoning backends and the scripted backend

### What a backend receives and returns

A reasoning backend receives one `brainiac-reasoning-request/v1` document and returns raw bytes.
In the library this is the trait `reasoning::Backend` with one method, `generate`. A backend gets no
workspace handle, no grant and no executor, so it cannot change anything; it can only propose.

| Request field | Content | Rule |
|---|---|---|
| `apiVersion` | `brainiac-reasoning-request/v1` | Any other value: `unsupported_reasoning_request`. |
| `run`, `task` | Typed ids | |
| `candidate` | Candidate digest | Binds the question to the source content. |
| `configuration` | Configuration digest | Binds the question to the frozen configuration. |
| `purpose` | `specify`, `plan`, `act` or `review` | Decides which reply kinds are accepted. |
| `prompt` | Host-written instruction | Not empty, at most 16384 bytes, no NUL. |
| `context` | Host-selected strings | At most 16 strings, each at most 4096 bytes, no NUL. |

The whole request is at most 64 KiB when serialized. A request outside these limits fails with
`reasoning_request_limit`.

The reply is one JSON frame. Its accepted shape depends on the purpose:

| Purpose | Accepted reply | Frame |
|---|---|---|
| `specify` | Specification draft | `brainiac-reasoning/v1` with body `spec_draft` |
| `plan` | Task plan draft, or a protocol `Plan` record (decoded, but not accepted by `plan generate`) | body `task_plan`, or body `plan_draft` |
| `act` | An action proposal bound to the same run, task and candidate | a `brainiac-protocol/v1` request frame |
| `review` | Review draft | body `review_draft` |
| any | Refusal with a reason (not blank, at most 4096 bytes) | body `refusal` |

```text
{"schema":"brainiac-reasoning/v1","body":{"spec_draft":{ a brainiac-feature-draft/v1 document }}}
{"schema":"brainiac-reasoning/v1","body":{"task_plan":{ a brainiac-task-plan-draft/v1 document }}}
{"schema":"brainiac-reasoning/v1","body":{"refusal":{"reason":"Insufficient context"}}}
```

A reply of the wrong kind for the purpose is rejected with `unexpected_reasoning_reply`. A result
frame, an evidence record or an approval can never be decoded as a proposal. This document covers
`specify` and `plan`; `act` and `review` are covered in
[supervision-and-completion.md](supervision-and-completion.md).

### Why a scripted backend exists

A live model costs money, needs a network and gives a different answer each time. A test that
depends on one cannot be repeated. The scripted backend replaces the model with a file of prepared
answers. It reads no clock, no environment variable and no network, so the same script and the same
request always produce the same result. It is the backend the offline planning tests use, and the
only backend that `spec plan` and `plan generate` accept.

### What a script is

```json
{
  "apiVersion": "brainiac-script/v1",
  "name": "success",
  "steps": [
    { "request": "<request digest>", "output": "<one raw reply frame, as a JSON string>" }
  ]
}
```

| Field | Rule |
|---|---|
| `apiVersion` | `brainiac-script/v1`, else `unsupported_reasoning_script`. |
| `name` | 1 to 128 characters from `A-Z a-z 0-9 _ -`. |
| `steps` | 1 to 32 steps, used in order. |
| `steps[].request` | The digest of the one request this step answers. |
| `steps[].output` | The reply bytes, at most 64 KiB. The content is not checked when the script is read, so a script can hold a malformed reply on purpose. |

A script file is at most 1 MiB and at most 32 JSON levels deep. Unknown fields are rejected. The
script has no templates, no variable substitution and no commands.

### How a request digest binds an answer to one request

The request digest is the SHA-256 of the request written as compact JSON with object keys sorted at
every level and array order kept. Every field takes part. White space and key order in the file do
not change the digest; any change to the run, task, candidate, configuration, purpose, prompt or
context does.

The scripted backend keeps a cursor that starts at step 0. For each request it computes the digest
and compares it with the `request` of the step under the cursor:

- **No match:** it returns `reasoning_request_mismatch` and the cursor does not move. An answer
  written for one source tree is never replayed against another.
- **Match:** it consumes the step and decodes `output`. A malformed or wrong-kind output still
  consumes the step and is reported as `invalid_output` with a code. A refusal also consumes it.
- **No step left:** `reasoning_script_exhausted`.

Each consumed step produces a turn record (`brainiac-scripted-turn/v1`) with the script identity
(SHA-256 of the script file bytes), the step index, the request digest, the digest of the raw output
and the decoded outcome. Raw malformed text is never returned; only its digest is.

### The `script` commands

Script and request files are read from a bundle directory given with `--bundle`. The `--file` path
is relative to it, has at most 16 components, and may not contain `.`, `..` or `.git` components.
Symbolic links and files with more than one hard link are refused.

| Command | Purpose |
|---|---|
| `brainiac script schema` | Print the script schema ([schemas/script-v1.json](../../schemas/script-v1.json)). |
| `brainiac script request-schema` | Print the request schema ([schemas/reasoning-request-v1.json](../../schemas/reasoning-request-v1.json)). |
| `brainiac script check --bundle DIR --file REL` | Validate a script's structure and limits. |
| `brainiac script request-digest --bundle DIR --file REL` | Print the digest of one request file. |
| `brainiac script replay --bundle DIR --file REL --requests REL` | Feed a batch of requests to a script and print the turns. |

The examples below use [examples/reasoning](../../examples/reasoning/README.md) and run from the
repository root.

```console
$ brainiac script check --bundle examples/reasoning --file success.script.json
{
  "mode": "proposal-only",
  "name": "success",
  "schema": "brainiac-script-check/v1",
  "script": "0bdadf0f25bca55a3556687019fd63a39dd34807b7adb67906361d655148e52e",
  "steps": 1
}
$ brainiac script request-digest --bundle examples/reasoning --file success.request.json
{
  "request": "17c10d641d0b4981c07060b4f2e9ff5cecf2201ec49652c343b2a1a7805b9f17",
  "schema": "brainiac-reasoning-request-digest/v1"
}
```

The digest printed by `request-digest` is the value in `steps[0].request` of `success.script.json`.
That equality is the binding. `script replay` takes a batch file (`brainiac-reasoning-requests/v1`
with a `requests` array of 1 to 32 requests) that must hold exactly one request per script step:

```console
$ brainiac script replay --bundle examples/reasoning --file success.script.json --requests success.requests.json
{
  "exhausted": true,
  "invalidOutput": false,
  "mode": "proposal-only",
  "schema": "brainiac-script-replay/v1",
  "script": "0bdadf0f25bca55a3556687019fd63a39dd34807b7adb67906361d655148e52e",
  "turns": [
    {
      "index": 0,
      "outcome": {
        "reply": {
          "proposal": {
…
          }
        }
      },
      "request": "17c10d641d0b4981c07060b4f2e9ff5cecf2201ec49652c343b2a1a7805b9f17",
      "response": "9d7e5b3fd020212f06bca29eaf8553fa2c7b25b0d1fd69b6076f0fe079513c71",
      "schema": "brainiac-scripted-turn/v1",
      "script": "0bdadf0f25bca55a3556687019fd63a39dd34807b7adb67906361d655148e52e"
    }
  ]
}
```

`exhausted` says the script has no step left. It does not say that any work was done: replay runs
no action. Exit status is 0 when every output decodes (a refusal counts as decoded), 3 when at
least one matched output is invalid, and 2 for a diagnostic.

Two refusals from the same bundle. The `forged-result` script answers with a passing evidence
record where a proposal is expected. The second command replays a script against requests it was
not written for.

```console
$ brainiac script replay --bundle examples/reasoning --file forged-result.script.json --requests forged-result.requests.json --json
{"exhausted":true,"invalidOutput":true,"mode":"proposal-only","schema":"brainiac-script-replay/v1","script":"9ce1c879b4853c3f87a696cbcb7dc23e1cef19b631ed68dbbda59ba74dea4f8c","turns":[{"index":0,"outcome":{"invalid_output":{"code":"expected_reasoning_proposal"}},"request":"17c10d641d0b4981c07060b4f2e9ff5cecf2201ec49652c343b2a1a7805b9f17","response":"98894b9da529fade857e7f0710944cf40c18140aa46770329091880f1ad836c9","schema":"brainiac-scripted-turn/v1","script":"9ce1c879b4853c3f87a696cbcb7dc23e1cef19b631ed68dbbda59ba74dea4f8c"}]}
$ brainiac script replay --bundle examples/reasoning --file success.script.json --requests plan.requests.json
{
  "error": "reasoning_request_mismatch",
  "schema": "brainiac-diagnostic/v1"
}
```

The first exits with status 3 and the report on standard output. The second exits with status 2 and
the diagnostic on standard error; a mismatched batch prints no partial transcript.

## The two-step shape

Specification and task planning use the same two steps.

1. **Prepare.** The engine reads the operator's input file, the workspace and the frozen
   configuration, builds the reasoning request and prints it with its `requestDigest`. No backend
   runs. The preparation is saved in the store. Running prepare twice on unchanged inputs prints the
   same bytes.
2. **Generate.** The engine prepares again, hands the request to the scripted backend, consumes one
   matching step, validates the draft and saves a result in the store.

The split exists because the question must be fixed before anyone answers it. The request digest
from step 1 is what a script step must name. If the input file or a source file in the workspace
changes between the two steps, or the workspace comes from another snapshot, step 2 builds a
different request, the digest differs and the old answer is refused with
`reasoning_request_mismatch`. Skill text and the Blueprint are read from the snapshot, so editing
the live files changes nothing until a new snapshot is captured.

Both steps take the same host arguments:

| Argument | Meaning | Rule |
|---|---|---|
| `--root DIR` | Workspace root | |
| `--run ID` | Run name | The workspace must exist. |
| `--store DIR` | Store that holds the snapshot | Must not contain, or lie inside, the workspace root or the project: `overlapping_governance_store`. |
| `--file INPUT` | Operator input file, at most 64 KiB | Must lie outside the workspace root and the project: `untrusted_feature_input`. |
| `--bundle DIR --script REL` | Script (generate step only) | Same path rules as the `script` commands. |

The input must be outside the project because repository content is untrusted data. A file inside
the source tree could be written by a patch, and would then define its own requirements.

Neither step writes to `source`, `build` or `scratch`, runs a tool, or records a journal action.

## Feature specification

### Input: `brainiac-feature-input/v1`

All fields are required. Unknown fields are rejected.
Schema: [schemas/feature-input-v1.json](../../schemas/feature-input-v1.json), also printed by
`brainiac spec input-schema`.

| Field | Meaning | Rule |
|---|---|---|
| `apiVersion` | `brainiac-feature-input/v1` | |
| `id`, `project`, `task` | `spec:…`, `project:…`, `task:…` | Typed ids. |
| `revision` | Revision of this input | Integer, at least 1. |
| `request` | The feature request in plain text | Not blank, at most 8192 bytes. |
| `needs` | Operator-written anchors `{id, statement}` | At most 32, unique ids, statement at most 2048 bytes. |
| `nonGoals`, `constraints` | Text lists | At most 32 entries each, unique, each at most 2048 bytes. |
| `questions` | Open operator questions `{id, statement}` | At most 32, unique ids. |
| `skills` | Skill ids to select explicitly | At most 64, unique. |

An **anchor** is a statement the specification must cover. With an empty `needs` list the whole
request becomes one anchor with the id `request`. A model cannot add anchors: they come only from
this file.

### What `spec prepare` builds

`spec prepare` produces a `brainiac-feature-preparation/v1` record with:

- `input` and `inputDigest`: the operator input and its digest.
- `discovery` and `discoveryDigest`: what the engine read from the candidate (build files, toolchain
  files, manifest declarations). These are declarations in files, not results of a compiler run.
- `protectedConstraints`: built by the host from the Blueprint and discovery, never copied from a
  model. It holds the language, the policy `preserve-project`, the declared standards and build
  settings, the Blueprint's `requiredChecks` and the verification profile when one is configured.
- `skillLock`: the id of the skill lock for task kind `feature` and role `planner`.
- `issues`: discovery gaps found before any model output (code `project_discovery_incomplete`).
- `request`: the reasoning request with purpose `specify`.

The request context is built in a fixed order: the selected skill texts, the operator input, the
anchors, the discovery record and the protected constraints. Each value is cut into strings of at
most 4096 bytes with a one-line label. If more than 16 strings are needed, prepare fails with
`feature_context_limit`; nothing is dropped silently.

### Draft: `brainiac-feature-draft/v1`

Schema: [schemas/feature-draft-v1.json](../../schemas/feature-draft-v1.json), also printed by
`brainiac spec draft-schema`. A draft that breaks a rule in this table is refused with the code
shown.

| Field | Rule | Code |
|---|---|---|
| `apiVersion` | `brainiac-feature-draft/v1` | `invalid_feature_draft` |
| `scope`, `nonGoals` | 1 to 32 unique texts each | `invalid_feature_draft` |
| `proposedConstraints` | 0 to 32 unique texts | `invalid_feature_draft` |
| `requirements` | 1 to 64 | `invalid_feature_draft` |
| `requirements[].id` | `requirement:…`, unique | `invalid_feature_requirement` |
| `requirements[].description` | Not blank, at most 2048 bytes | `invalid_feature_requirement` |
| `requirements[].mandatory` | Boolean | |
| `requirements[].userNeeds` | Anchor ids, at most 64, unique; each must exist in the input | `unknown_requirement_user_need` |
| `requirements[].assumptions` | Assumption ids; each must exist in `assumptions` | `unknown_requirement_assumption` |
| `requirements[]` origin | `userNeeds` and `assumptions` may not both be empty | `requirement_origin_required` |
| `requirements[].acceptance` | 0 to 16 criteria | `invalid_feature_requirement` |
| each criterion | `{id, given, when, then, method, oracle}`; ids unique in the whole draft; texts not blank, at most 2048 bytes; `method` is `test`, `inspection`, `analysis` or `benchmark` | `invalid_acceptance_criterion` |
| `assumptions` | 0 to 32 `{id, statement, consequence}`, unique ids | `invalid_feature_assumption` |
| `gaps` | 0 to 32 `{id, question, consequence, requirements}`; listed requirements must exist | `invalid_feature_gap` |
| `projectChanges` | 0 to 32 `{setting, proposed, reason}` | `invalid_project_change` |
| whole draft | At most 64 KiB, no unknown fields | `feature_document_limit`, `invalid_reasoning_output` |

An acceptance criterion is a proposed way to verify a requirement. It is not a test result.

### Result: `brainiac-feature-plan-result/v1`

`spec plan` prints `{ "id": …, "report": … }` and saves the report in the store under `id`.

| `status` | Meaning | Exit status |
|---|---|---|
| `draft` | The draft is valid and no issue was found. It is still not approved by anyone. | 0 |
| `needs_clarification` | The draft is valid but at least one issue remains. A specification is included. | 3 |
| `refused` | The backend refused. No specification. | 3 |
| `invalid_output` | The reply was malformed, of the wrong kind, or broke a draft rule. No specification. | 3 |

Issues have `code`, `source`, `reference` and `detail`. Any issue makes the status
`needs_clarification`:

| Issue code | Raised when |
|---|---|
| `uncovered_operator_need` | An anchor is not named in `userNeeds` of any mandatory requirement. |
| `unresolved_operator_question` | The input lists a question. A model cannot answer it. |
| `missing_acceptance` | A mandatory requirement has no acceptance criterion. |
| `unconfirmed_requirement_assumption` | A mandatory requirement depends on an assumption. |
| `unconfirmed_assumption` | The draft declares an assumption. |
| `unresolved_model_gap` | The draft declares a gap. |
| `project_change_requires_resolution` | The draft asks to change a project setting. |
| `project_discovery_incomplete` | A build manifest could not be read, or a build or toolchain file is unsupported or unreadable. |

The only way to clear an operator question, an assumption or a gap is a revised input file. That
changes the request digest, so a new answer is needed.

The final specification (`report.specification`, schema `brainiac-feature-spec/v1`, published as
[schemas/feature-spec-v1.json](../../schemas/feature-spec-v1.json) and by `brainiac spec schema`)
has four field groups:

| Group | Fields | Written by |
|---|---|---|
| Binding | `run`, `task`, `candidate`, `configuration`, `input`, `discovery`, `skillLock`, `preparation`, `reasoningRequest` | Host. Digests and ids that tie the specification to one run, one source state and one question. |
| Operator input | `operatorInput` | Operator. The input file, unchanged. |
| Protected constraints | `protectedConstraints` | Host. The model cannot replace them. |
| Proposal | `proposed` | Model. The validated draft, kept apart from the operator's words. |

`report.reasoning` records the script identity, the step index and the request and response
digests.

## Task plan

### Input: `brainiac-task-plan-input/v1`

Schema: [schemas/task-plan-input-v1.json](../../schemas/task-plan-input-v1.json), also printed by
`brainiac plan input-schema`.

| Field | Meaning | Rule |
|---|---|---|
| `apiVersion` | `brainiac-task-plan-input/v1` | |
| `id`, `task` | `plan:…` and the planning `task:…` | Typed ids. |
| `specification` | The `id` printed by `spec plan` | A digest of a stored result, not a `spec:…` id. |
| `previous` | The `id` of the plan result this plan revises, or `null` | Optional. |
| `reason` | Why this plan or revision is made | Not blank, at most 2048 bytes. |
| `evidence` | Ids of stored observations that led to the revision | At most 64, unique. Each must exist in the store and match its hash. Their bytes are not put into the request. |
| `skills` | Skill ids to select explicitly | At most 64, unique. |

### Admission: what `plan prepare` checks before any model output

1. The specification result must have status `draft` and no issues: `specification_not_ready`.
2. The engine prepares the specification again from its stored operator input against the current
   workspace. Every binding, the protected constraints and the gap analysis must be unchanged:
   `stale_or_invalid_specification`. A specification written for an earlier candidate cannot be
   planned.
3. With `previous` set, the earlier result must have status `draft` (`previous_plan_not_ready`) and
   must still validate against its own specification (`invalid_stored_plan`). The plan id, the
   planning task, the run, the configuration, the `spec:…` id and the project must be the same, the
   operator input revision must not decrease, and a changed operator input needs a higher revision:
   `plan_revision_lineage_mismatch`.
4. The plan `revision` is set by the host: 1 without `previous`, otherwise the earlier revision
   plus 1.

Prepare then computes the **required checks**: `build` and `behavior-tests` always, plus the
Blueprint's `requiredChecks`, plus every check named by the verification profile, plus `sanitizer`
when the profile risk is `elevated` and `benchmark` when the profile sets `performanceRequired`. It
reads `wallTimeSeconds` and `repairLimit` from the Blueprint's `execution` section. The request
(purpose `plan`) carries the skill texts, the plan input, the complete specification, the required
checks with the budget, and the earlier plan when there is one.

### Draft: `brainiac-task-plan-draft/v1`

Schema: [schemas/task-plan-draft-v1.json](../../schemas/task-plan-draft-v1.json), also printed by
`brainiac plan draft-schema`. A draft is `{ "apiVersion", "tasks" }` with 1 to 64 tasks
(`invalid_task_plan_draft`).

| Task field | Rule | Code |
|---|---|---|
| `id` | `task:…`, unique | `invalid_plan_task` |
| `title` | Not blank, at most 2048 bytes | `invalid_plan_task` |
| `role` | `designer`, `implementer`, `tester` or `reviewer` | `invalid_reasoning_output` |
| `dependsOn` | At most 64 unique task ids, not the task itself | `invalid_plan_task` |
| `dependsOn` targets | Every id names a task in the draft; no cycle | `unknown_task_dependency`, `task_dependency_cycle` |
| `budget` | `wallTimeSeconds` and `maxAttempts`, both at least 1 | `invalid_plan_task` |
| `requiredOutputs` | Exactly the output of the role: `design`, `patch`, `check-results`, `review` | `invalid_plan_task` |
| `requirements` | 1 to 64 unique `requirement:…` ids | `invalid_plan_task` |
| `checks` | At most 64 `{id, kind, requirement, acceptance}` | `invalid_plan_task` |

A check proposes one verification. Rules for checks (`invalid_plan_check`): `id` and `kind` are
plain names; check ids are unique in the whole draft; only `tester` and `reviewer` tasks carry
checks; the kinds `build`, `behavior-tests`, `sanitizer` and `benchmark` belong to a `tester`; the
kind `review` belongs to a `reviewer`; a check that lists `acceptance` ids must name a
`requirement`.

A role label grants nothing. It states which output the task must produce.

After the structural rules, the engine checks the draft against the specification and the frozen
limits:

| Rule | Code |
|---|---|
| Every task requirement exists in the specification. | `unknown_plan_requirement` |
| For each requirement of a `tester` or `reviewer` task, at least one `implementer` task has that requirement and every such task is a direct or indirect prerequisite. | `check_requires_upstream_implementation` |
| A check's `requirement` exists in the specification and is one of the task's requirements. | `unknown_check_requirement`, `check_requirement_not_in_task` |
| Each `acceptance` id of a check belongs to that requirement. | `unknown_acceptance_criterion` |
| The check kind matches the criterion's method: `test` → `behavior-tests`, `inspection` → `review`, `analysis` → `requirement-coverage`, `benchmark` → `benchmark`. | `acceptance_check_method_mismatch` |
| A `review` check has every `tester` task as a direct or indirect prerequisite. | `review_requires_upstream_checks` |
| Every required check kind appears in at least one check. | `missing_protected_check` |
| Every mandatory requirement has an `implementer` task. | `missing_requirement_task` |
| Every acceptance criterion of every mandatory requirement is covered by a check. | `missing_requirement_check_coverage` |
| For each task, `maxAttempts - 1` is at most `repairLimit`; the sum of `wallTimeSeconds × maxAttempts` over all tasks is at most the Blueprint `wallTimeSeconds`. | `plan_budget_exceeded` |

### Result: `brainiac-task-plan-result/v1`

`plan generate` prints `{ "id": …, "report": … }`. The report has `status` (`draft`, `refused` or
`invalid_output`), `plan` (present only for `draft`), `diagnostic` (the refusal code, else `null`),
`preparation` and `reasoning`. Exit status is 0 for `draft` and 3 otherwise.

The final plan (`report.plan`, schema `brainiac-task-plan/v1`, published as
[schemas/task-plan-v1.json](../../schemas/task-plan-v1.json) and by `brainiac plan schema`):

| Group | Fields | Meaning |
|---|---|---|
| Identity | `input`, `revision` | The plan input and the host-assigned revision. |
| Binding | `run`, `candidate`, `configuration`, `preparation`, `skillLock` | What the plan was made for. |
| Frozen limits | `protectedConstraints`, `requiredChecks`, `wallTimeSeconds`, `repairLimit` | Copied from the specification and the Blueprint. |
| Graph | `graph` | The validated draft. |
| Order | `order` | Task ids, prerequisites first. Built by repeated passes over the tasks in id order; a task is placed when all its prerequisites are placed. |
| Revision diff | `diff` | See below. |

`diff` compares the new graph with the graph of `previous`:

| Field | Content |
|---|---|
| `added`, `removed` | Task ids present on one side only. |
| `changed` | Task ids whose definition differs in any field. |
| `contextChanged` | `true` when the candidate, configuration, specification result, skill lock or evidence list differs from the earlier plan. |
| `invalidated` | Added, removed and changed tasks, plus every task that depends on one of them in the old or the new graph. When `contextChanged` is `true`, every task. |
| `retainedDefinitions` | Tasks of the new graph that are not invalidated. |

`retainedDefinitions` says a task definition is unchanged. It does not say that earlier work on that
task may be reused. A first plan has every task under `added` and `invalidated`. Earlier results
stay in the store; a revision deletes nothing.

## What the model sees: context, and the `context` commands

The context of a specification or plan request is assembled by the engine, as described above.
The operator controls it through the input file and through the skill selection configuration
frozen in the snapshot. Neither `spec prepare` nor `plan prepare` reads a file from the repository
on request of a model.

`context select` is a separate, explicit mechanism for placing named source files or stored
artifacts into a request. It produces a manifest (`brainiac-context-manifest/v1`) and saves it in
the store. In the library, `Supervisor::reason_with_context` attaches such a selection to the
request of a workflow task. No CLI command attaches a stored manifest to a `spec` or `plan` request,
so today `context select` does not change what the two planning commands send.

| Command | Purpose |
|---|---|
| `brainiac context schema` | Print the selection input schema ([schemas/context-selection-v1.json](../../schemas/context-selection-v1.json)). |
| `brainiac context select --root DIR --run ID --store DIR --file INPUT --grant GRANT` | Select the items and print the manifest. |

The selection input (`brainiac-context-selection/v1`) names the run, task, candidate and
configuration, a total budget (`maxBytes` at most 32768, `maxItems` at most 16) and at most 64
items. `maxItems` counts the context strings produced, not the items listed: one item is cut into
strings of at most 2,048 bytes, so a required file of 3,000 bytes needs `maxItems` of 2 or more. Each item has a `source` (`{"kind":"file","path":…}` relative to the workspace `source` area,
or `{"kind":"artifact","id":…}`), a `reason`, a `required` flag and a `maxBytes` of at most 65536.
The grant is a second host file, outside the workspace and the project:

```json
{"request":"8dad176d2c1ec137ad72dd1d1976fe7f1d649ccec363db8584d0395b94b68205","sources":["parser/src/lib.rs"],"artifacts":[],"expiresMs":4102444800000}
```

`request` is the digest of the selection input in the same canonical form as a request digest
(compact JSON, sorted keys). No CLI command prints it; compute the SHA-256 of that form, or use
`context::Input::digest` in the library. `expiresMs` is a time in milliseconds since the Unix epoch.
Each selected piece becomes one context string that carries `"trust":"untrusted_data"`, the source,
its hash and a byte offset. A required item that does not fit is an error, never a silent cut. The
template [examples/context/selection.json](../../examples/context/README.md) holds placeholder
digests and must be edited before use. [providers.md](providers.md) describes how context reaches a
provider.

## Worked example

The example builds a scratch workspace under `/tmp/demo` from the fixtures in `examples/` and runs
both planning steps. Commands run from the repository root. Every digest is computed from file
content, so your values differ from the ones shown if any fixture differs.

### 1. Snapshot and workspace

The project must be the root of a Git worktree; files do not need to be committed. The stock
`examples/policies/source.json` does not select the `parser` directory of the Rust fixture, so the
example writes a policy that does.

```bash
mkdir -p /tmp/demo/work /tmp/demo/store /tmp/demo/host/scripts
cp -R examples /tmp/demo/bundle
cp -R examples/targets/rust /tmp/demo/project
git init -q /tmp/demo/project
cat > /tmp/demo/bundle/policies/source.json <<'EOF'
{"apiVersion":"brainiac-snapshot-policy/v1","include":["src","parser","Cargo.toml","Cargo.lock","rust-toolchain.toml","CMakeLists.txt","CMakePresets.json"],"exclude":[]}
EOF
```

```console
$ brainiac snapshot capture --project /tmp/demo/project --bundle /tmp/demo/bundle \
    --file blueprints/rust-native-planning.json --plan plans/feature.json \
    --policy policies/source.json --store /tmp/demo/store
{
  "configurationFiles": 15,
  "configurationSha256": "8202469c3c167d7c118f1eb33a347ee6e3cec34317505f85cb15e106b0a54995",
  "exclusions": [],
  "id": "0469df983510bfa9326ff05a481bc5d159b7fccdaad226326a659a02b1e3f913",
  "schema": "brainiac-snapshot-receipt/v1",
  "sourceFiles": 5,
  "sourceSha256": "ea45254c1b15a04625f258f72abf71f338e4ec0e146530d7fa89e123b6a09427"
}
$ brainiac workspace create --root /tmp/demo/work --run demo --store /tmp/demo/store \
    --snapshot 0469df983510bfa9326ff05a481bc5d159b7fccdaad226326a659a02b1e3f913
{
  "configuration": "8202469c3c167d7c118f1eb33a347ee6e3cec34317505f85cb15e106b0a54995",
…
  "run": "demo",
  "schema": "brainiac-workspace/v1",
  "snapshot": "0469df983510bfa9326ff05a481bc5d159b7fccdaad226326a659a02b1e3f913",
  "state": "ready"
}
```

[snapshots-workspaces-evidence.md](snapshots-workspaces-evidence.md) explains these two commands.

### 2. Prepare the specification

The input is [examples/specifications/parser-input.json](../../examples/specifications/README.md):
one request, two anchors (`parse`, `reject`), no questions.

```console
$ cp examples/specifications/parser-input.json /tmp/demo/host/feature-input.json
$ brainiac spec prepare --root /tmp/demo/work --run demo --store /tmp/demo/store \
    --file /tmp/demo/host/feature-input.json
{
  "id": "81ff9203fd68ab1bd388e9f95022d085b95d5634c1230736f7df1c66d8af271a",
  "prepared": {
…
    "issues": [],
…
    "request": {
      "apiVersion": "brainiac-reasoning-request/v1",
      "candidate": "b51dbf477966ca19bbfddc1c43c22ebb9bc79300db197debcbbe9574f0effaf4",
      "configuration": "8202469c3c167d7c118f1eb33a347ee6e3cec34317505f85cb15e106b0a54995",
…
      "purpose": "specify",
      "run": "run:demo",
      "task": "task:specify"
    },
    "schema": "brainiac-feature-preparation/v1",
    "skillLock": "68ac261054eac7429229972058ef9f97b769aa65255400506f75ce96ea69c662"
  },
  "requestDigest": "4b7e7eba4a93f204f083da2ce4a8c681f4b749f158f2bea5b9c4409f7fa3ecd2"
}
```

The full output is about 19 KB. The request context holds seven strings: three skill texts, the
operator input, the anchors, the discovery record and the protected constraints.

### 3. Bind a script and produce the specification

`examples/specifications/parser.script.json` holds a complete `spec_draft` reply and a `request` of
64 zeros, which matches no request. Binding the script means writing the `requestDigest` there.

```console
$ sed 's/"0\{64\}"/"4b7e7eba4a93f204f083da2ce4a8c681f4b749f158f2bea5b9c4409f7fa3ecd2"/' \
    examples/specifications/parser.script.json > /tmp/demo/host/scripts/spec.script.json
$ brainiac spec plan --root /tmp/demo/work --run demo --store /tmp/demo/store \
    --file /tmp/demo/host/feature-input.json \
    --bundle /tmp/demo/host/scripts --script spec.script.json
{
  "id": "858f1ce8e127b6110994d2e99ac14966e82b36d4a492075369b011949001309c",
  "report": {
    "issues": [],
    "reasoning": {
      "index": 0,
      "request": "4b7e7eba4a93f204f083da2ce4a8c681f4b749f158f2bea5b9c4409f7fa3ecd2",
      "response": "5ac2074fcba18f18047cba6c21ca53e1e52670459d97ac4f887c7b9af72a3397",
      "script": "e80223afef9e5a42e9577ce6b09d116c8d22239420128e04a8a6feb2580404d2"
    },
    "schema": "brainiac-feature-plan-result/v1",
    "specification": {
      "candidate": "b51dbf477966ca19bbfddc1c43c22ebb9bc79300db197debcbbe9574f0effaf4",
…
      "preparation": "81ff9203fd68ab1bd388e9f95022d085b95d5634c1230736f7df1c66d8af271a",
…
      "reasoningRequest": "4b7e7eba4a93f204f083da2ce4a8c681f4b749f158f2bea5b9c4409f7fa3ecd2",
      "run": "run:demo",
      "schema": "brainiac-feature-spec/v1",
…
    },
    "status": "draft"
  }
}
```

Exit status 0. The draft has one mandatory requirement, `requirement:decimal`, that names both
anchors and has two acceptance criteria with method `test`: `AC-boundaries` and `AC-caller-limit`.

### 4. Prepare and generate the task plan

The plan input names the specification result by its `id`.

```console
$ sed 's/"0\{64\}"/"858f1ce8e127b6110994d2e99ac14966e82b36d4a492075369b011949001309c"/' \
    examples/task-plans/parser-input.json > /tmp/demo/host/plan-input.json
$ brainiac plan prepare --root /tmp/demo/work --run demo --store /tmp/demo/store \
    --file /tmp/demo/host/plan-input.json
{
  "id": "2c85fac2c2115c53c78068a946969aee5996b0bf78d6ce9582b79bb66eb11d86",
  "prepared": {
…
    "repairLimit": 3,
…
    "requiredChecks": [
      "behavior-tests",
      "build",
      "requirement-coverage",
      "review"
    ],
    "revision": 1,
    "schema": "brainiac-task-plan-preparation/v1",
…
    "wallTimeSeconds": 1800
  },
  "requestDigest": "98102754b6ceaa32d116e24481a464115c907967b7bc1013c995efbeeeac2939"
}
$ sed 's/"0\{64\}"/"98102754b6ceaa32d116e24481a464115c907967b7bc1013c995efbeeeac2939"/' \
    examples/task-plans/parser.script.json > /tmp/demo/host/scripts/plan.script.json
$ brainiac plan generate --root /tmp/demo/work --run demo --store /tmp/demo/store \
    --file /tmp/demo/host/plan-input.json \
    --bundle /tmp/demo/host/scripts --script plan.script.json
{
  "id": "d07ec48e2fb4f0d636f3e70bcfd4550a95bf6095971aac3a3d5284c27dc32745",
  "report": {
    "diagnostic": null,
    "plan": {
…
      "order": [
        "task:design",
        "task:implement",
        "task:verify",
        "task:review"
      ],
…
      "revision": 1,
      "run": "run:demo",
      "schema": "brainiac-task-plan/v1",
…
    },
…
    "schema": "brainiac-task-plan-result/v1",
    "status": "draft"
  }
}
```

Exit status 0. The graph has four tasks. `task:verify` (tester) carries the checks `build` and
`parser-cases` (kind `behavior-tests`, covering both acceptance ids). `task:review` (reviewer)
carries `review` and `coverage` (kind `requirement-coverage`). The budget is 4 tasks × 60 s × 2
attempts = 480 s, within 1800 s. The `id` `d07ec48e…` is the value for `workflow start --plan`.

### 5. Revise the plan

A revision names the earlier result in `previous`, gives a new `reason`, and needs a new answer
because the request changed. With `previous` set to `d07ec48e…`, the reason
`Give verification more wall time` and a draft in which only `task:verify` has
`wallTimeSeconds` 120, `plan generate` returned revision 2 with this diff:

```text
      "diff": {
        "added": [],
        "changed": [
          "task:verify"
        ],
        "contextChanged": false,
        "invalidated": [
          "task:review",
          "task:verify"
        ],
        "removed": [],
        "retainedDefinitions": [
          "task:design",
          "task:implement"
        ]
      },
```

`task:review` is invalidated because it depends on the changed task.

## Refusals

Three places report a problem:

| Where | Form | Exit status |
|---|---|---|
| A report with a status other than `draft` | JSON on standard output; the report is saved in the store | 3 |
| A diagnostic | `{"schema":"brainiac-diagnostic/v1","error":"<code>"}` on standard error; nothing is saved | 2 |
| Output could not be written | | 1 |

### Real refusals from the worked example

A draft that declares an assumption and a gap (`examples/specifications/ambiguous.script.json`,
bound to the same digest) is valid but not ready. The report lists three issues; the middle one,
`unconfirmed_assumption`, is cut here. Exit status 3:

```console
$ brainiac spec plan --root /tmp/demo/work --run demo --store /tmp/demo/store \
    --file /tmp/demo/host/feature-input.json \
    --bundle /tmp/demo/host/scripts --script ambiguous.script.json
{
  "id": "0203df9ffeb94052be84db0212fbdb2d169cf7874c343bb74a6de1da832aacfa",
  "report": {
    "issues": [
      {
        "code": "unconfirmed_requirement_assumption",
        "detail": "Mandatory requirement depends on unconfirmed assumptions.",
        "reference": "requirement:decimal",
        "source": "model-assumption"
      },
…
      {
        "code": "unresolved_model_gap",
        "detail": "Must callers distinguish overflow from invalid syntax?",
        "reference": "error-details",
        "source": "model-proposal"
      }
    ],
…
    "status": "needs_clarification"
  }
}
```

Planning from that result is refused before any model output. Exit status 2:

```console
$ brainiac plan prepare --root /tmp/demo/work --run demo --store /tmp/demo/store \
    --file /tmp/demo/host/plan-input-ambiguous.json
{
  "error": "specification_not_ready",
  "schema": "brainiac-diagnostic/v1"
}
```

A changed input (one sentence added to `request`) with the script bound to the earlier request.
Exit status 2:

```console
$ brainiac spec plan --root /tmp/demo/work --run demo --store /tmp/demo/store \
    --file /tmp/demo/host/feature-input-v2.json \
    --bundle /tmp/demo/host/scripts --script spec.script.json
{
  "error": "reasoning_request_mismatch",
  "schema": "brainiac-diagnostic/v1"
}
```

A plan draft in which `task:design` depends on `task:review`. Exit status 3:

```console
$ brainiac plan generate --root /tmp/demo/work --run demo --store /tmp/demo/store \
    --file /tmp/demo/host/plan-input.json \
    --bundle /tmp/demo/host/scripts --script plan-cycle.script.json
{
  "id": "75e74fc0bd5b495108100be099c97c8d3633c662a141598c4f02d81dfa2e749e",
  "report": {
    "diagnostic": "task_dependency_cycle",
    "plan": null,
…
    "schema": "brainiac-task-plan-result/v1",
    "status": "invalid_output"
  }
}
```

Other drafts tried against the same prepared request, each with status `invalid_output`:

| Change to `examples/task-plans/parser-draft.json` | `diagnostic` |
|---|---|
| `task:verify` has no checks | `missing_protected_check` |
| `task:design` has `wallTimeSeconds` 1800 | `plan_budget_exceeded` |
| `task:review` depends only on `task:implement` | `review_requires_upstream_checks` |
| An extra field `"approved": true` | `invalid_reasoning_output` |
| The reply is a refusal frame | `model_refusal` (status `refused`) |

### Diagnostics (exit status 2) and what to do

| Code | Cause | Action |
|---|---|---|
| `invalid_arguments` | A missing, repeated or unknown option. | Compare with `brainiac --help`. |
| `invalid_workspace_root`, `invalid_store_root` | The `--root` or `--store` directory cannot be resolved. | Fix the path. |
| `untrusted_feature_input` | The input file is inside the workspace root or the project. | Move it to a host directory. |
| `overlapping_governance_store` | The store and the workspace root or project contain each other. | Use separate directories. |
| `input_unreadable`, `input_limit` | The input file cannot be opened, or exceeds 64 KiB. | Fix the path or shorten the file. |
| `invalid_feature_document`, `invalid_feature_input`, `invalid_feature_anchors`, `feature_document_limit` | The feature input is not valid JSON for the schema, breaks a field rule, has a bad or repeated anchor id, or is too large. | Check it against `brainiac spec input-schema` and the input table. |
| `invalid_task_plan`, `invalid_task_plan_input`, `task_plan_limit` | The same for the plan input. | Check it against `brainiac plan input-schema`. |
| `sensitive_feature_content`, `sensitive_plan_content` | The input, the request or the draft contains a known secret pattern (a private key header, or a token with a prefix such as `AKIA`, `ghp_`, `sk-ant-`). This is a fixed list, not a general secret detector. | Remove the secret. |
| `governance_not_configured` | The Blueprint has no `governance.skills` entry. | Capture with a Blueprint that names a skill selection file, for example `rust-native-planning.json`. |
| `required_skill_missing`, `required_skill_inapplicable`, `unknown_explicit_skill` | A required or explicitly named skill cannot be selected for the planner role. | See [skills-and-agents.md](skills-and-agents.md). |
| `feature_context_limit`, `reasoning_request_limit` | The context needs more than 16 strings, or the request exceeds a limit. | Shorten the input or select fewer skills. |
| `reasoning_request_mismatch` | The script step is bound to a different request. | Run prepare again and bind the script to the new `requestDigest`. |
| `reasoning_script_exhausted` | The script has no step left. | Add a step. |
| `unsupported_reasoning_script`, `reasoning_script_limit`, `invalid_reasoning_document`, `reasoning_input_limit`, `reasoning_input_depth` | The script or request file has the wrong version, breaks a limit, is not valid for its schema, is larger than its limit, or is nested too deeply. | Run `brainiac script check`. |
| `unsupported_reasoning_batch`, `reasoning_batch_limit`, `reasoning_turn_count_mismatch` | The `--requests` file has the wrong version, has no or more than 32 requests, or does not have one request per step. | Fix the batch file. |
| `unsafe_reasoning_path`, `unsafe_reasoning_file`, `reasoning_bundle_unreadable` | The script path leaves the bundle, is a link, or the bundle cannot be opened. | Use a plain file inside the bundle. |
| `specification_not_ready`, `missing_specification`, `invalid_stored_specification` | The named result is not a `draft` without issues, or is not a specification result. | Produce a clean specification first. |
| `stale_or_invalid_specification` | The workspace, configuration or skills changed after the specification was made. | Run `spec prepare` and `spec plan` again. |
| `previous_plan_not_ready`, `missing_previous_plan`, `invalid_stored_plan`, `plan_revision_lineage_mismatch` | `previous` is not a usable earlier plan of the same lineage. | Name a `draft` plan result of the same plan id, task and run. |
| `artifact_unavailable`, `artifact_digest_mismatch`, `artifact_read_limit`, `invalid_artifact_id` | An id in `specification`, `previous` or `evidence` is not in the store, is corrupt, is too large, or is not a digest. | Check the id and the `--store` path. |
| `candidate_changed_during_specification`, `candidate_changed_during_planning` | A source file changed while the command ran. | Run it again on a quiet workspace. |
| `expected_git_worktree_root` | From `snapshot capture`: the project is not the root of a Git worktree. | Point `--project` at a worktree root. |

Codes inside an `invalid_output` report that are not in the draft tables above come from decoding
the reply frame: `invalid_reasoning_output` (not valid JSON for the frame, an unknown field or
value), `unsupported_reasoning_output` (unknown frame schema), `unexpected_reasoning_reply` (wrong
kind for the purpose), `reasoning_output_limit` (over 64 KiB), `reasoning_output_depth` (over 32
levels), `expected_reasoning_proposal` and `invalid_reasoning_proposal` (a protocol frame that is
not a valid action request), `invalid_reasoning_refusal` (blank or oversized reason), and
`unexpected_task_plan_reply` (a `plan_draft` body sent to `plan generate`).

`context select` has its own codes: `context_scope_mismatch` (the grant's `request` is not the
digest of the input, or the grant expired), `context_source_not_permitted` and
`context_artifact_not_permitted` (an item is not listed in the grant), `context_candidate_mismatch`
(the input names another run, candidate or configuration), `sensitive_context_path`,
`required_context_truncated`, `required_context_budget_exceeded`, `untrusted_context_input` (the
input or grant file is inside the workspace or project) and `overlapping_context_store`. With a
grant that lists no source:

```console
$ brainiac context select --root /tmp/demo/work --run demo --store /tmp/demo/store \
    --file /tmp/demo/host/selection.json --grant /tmp/demo/host/context-grant-empty.json
{
  "error": "context_source_not_permitted",
  "schema": "brainiac-diagnostic/v1"
}
```

## What validation does not prove

A `draft` status means the structure, the ids, the references, the coverage and the budget are
consistent. It does not mean the prose is complete, that an oracle is adequate, or that the plan is
a good one. A `draft` is not an approval and grants no permission. Checks named in a plan are
proposals; they run later, under the supervisor.

## What is not built

- **A live model for the two planning commands.** `spec plan` and `plan generate` accept only a
  script. Validation of live providers across the full loop is planned, not built: backlog task
  BRC-035.
- **A record of operator answers.** The engine does not store answers to questions, assumptions or
  gaps. A revised input file is the only way to resolve them.
- **A CLI path from a context manifest to a planning request.** `context select` stores a manifest;
  only the library attaches one to a request.

**Read next:** [supervision-and-completion.md](supervision-and-completion.md) · [skills-and-agents.md](skills-and-agents.md) · [providers.md](providers.md)
