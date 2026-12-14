# Task-plan examples

**Who this is for:** someone who has a feature specification and wants to turn it into an ordered
set of tasks with `brainiac plan`, using a scripted reply in place of a model.

This folder holds the operator's planning input and one scripted reply. This page shows how to
point the input at your specification, bind the script, and read the plan that comes out. It
continues from [the specification examples](../specifications/README.md): you need the `id` that
`spec plan` printed there.

## Terms

| Term | Meaning |
|---|---|
| Specification | The stored result of `spec plan`, identified by the top-level `id` of its output. |
| Task plan | A graph of tasks (`brainiac-task-plan/v1`). Each task has a role, the outputs it must produce, the tasks it depends on, a budget and the checks that close it. |
| Planning input | The operator's request for a plan (`brainiac-task-plan-input/v1`): which specification, which earlier plan it revises (if any), why, and which skills to load. |
| Draft | The reply to the planning request (`brainiac-task-plan-draft/v1`): the proposed tasks. Not trusted until validated. |
| Request digest | The SHA-256 that identifies the prepared planning request. Printed as `requestDigest`. |
| Acceptance criterion | One checkable statement of the specification, with an id such as `AC-boundaries`. |
| Role | Who a task is for: `designer`, `implementer`, `tester` or `reviewer`. A role selects instructions. It grants no permission. |

## Why a plan is validated and not taken as given

A model that plans its own work can leave out the test, put the review before the code, or skip
the criterion that is hard to meet. The engine therefore treats the plan as a draft and checks it
against things the model cannot change: every acceptance criterion of the specification must be
covered by a check, every dependency must exist, and the checks the project requires (`build`,
`behavior-tests`, `review`, `requirement-coverage`) must all be present.

Like the specification, the plan is made in two steps. `plan prepare` involves no model and builds
the exact request. `plan generate` obtains the reply and validates it. Nothing is executed by
either.

## The files

| File | What it is | Used by |
|---|---|---|
| `parser-input.json` | The planning input. Its `specification` is 64 zeros: a placeholder for your specification's `id`. It asks for the skills `native.decomposition` and `native.test-design`. | `plan prepare`, `plan generate` (`--file`) |
| `parser.script.json` | A script whose one step returns a four-task draft. Its `request` is 64 zeros: a placeholder. | `plan generate` (`--script`) |
| `parser-draft.json` | The same draft as a readable file. For reading; no command takes it. | |

The input names two of the five native skill packages, so the snapshot must have been captured with
a Blueprint that includes them: `blueprints/rust-native-planning.json` or
`blueprints/cpp-native-planning.json`.

## Try it

The outputs below continue the run `demo` from the specification examples. `/tmp/demo` stands for
the folder that holds the store, the workspaces and the operator's files. Your digests will differ.

1. Copy the two files outside the target and the workspace:

   ```bash
   cp examples/task-plans/parser-input.json /tmp/demo/host/plan-input.json
   cp examples/task-plans/parser.script.json /tmp/demo/scripts/plan.script.json
   ```

2. In `/tmp/demo/host/plan-input.json`, replace the 64 zeros of `specification` with the `id`
   printed by `spec plan`.

3. Prepare the request:

   ```console
   $ brainiac plan prepare --root /tmp/demo/work --run demo --store /tmp/demo/store \
       --file /tmp/demo/host/plan-input.json
   {
     "id": "1a838561e519df03db644380cd7b9d5986be7178dac65909a554fff114fdb891",
       …
       "previous": null,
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
       "skillLock": "66cbc684eaaa00b3ea1f1ad1a9e66f84d4c05c18aa74044d59efbebbd1369320",
       "specification": {
       …
       "wallTimeSeconds": 1800
     },
     "requestDigest": "6647509a7ae71fce3e739633453c244dbd93f9d16f725600d0671f8dce2c7000"
   }
   ```

   The engine has already fixed what the model may not change: the required checks, the repair
   limit and the time limit come from the Blueprint, not from the reply.

4. In `/tmp/demo/scripts/plan.script.json`, replace the 64 zeros of `steps[0].request` with the
   `requestDigest` from step 3.

5. Generate the plan:

   ```console
   $ brainiac plan generate --root /tmp/demo/work --run demo --store /tmp/demo/store \
       --file /tmp/demo/host/plan-input.json --bundle /tmp/demo/scripts --script plan.script.json
   {
     "id": "d5aefa57a2ba2c729d24f7f455a4c3c1eb7b90380cc95a25bda8fef12cfdf97f",
     "report": {
       "diagnostic": null,
       "plan": {
             …
             {
               "budget": {
                 "maxAttempts": 2,
                 "wallTimeSeconds": 60
               },
               "checks": [
                 {
                   "acceptance": [],
                   "id": "build",
                   "kind": "build",
                   "requirement": null
                 },
                 {
                   "acceptance": [
                     "AC-boundaries",
                     "AC-caller-limit"
                   ],
                   "id": "parser-cases",
                   "kind": "behavior-tests",
                   "requirement": "requirement:decimal"
                 }
               ],
               "dependsOn": [
                 "task:implement"
               ],
               "id": "task:verify",
               "requiredOutputs": [
                 "check-results"
               ],
               "requirements": [
                 "requirement:decimal"
               ],
               "role": "tester",
               "title": "Build and test parser acceptance boundaries"
         …
         "order": [
           "task:design",
           "task:implement",
           "task:verify",
           "task:review"
         ],
         …
         "repairLimit": 3,
         "requiredChecks": [
           "behavior-tests",
           "build",
           "requirement-coverage",
           "review"
         ],
         "revision": 1,
         "run": "run:demo",
         "schema": "brainiac-task-plan/v1",
       …
       "schema": "brainiac-task-plan-result/v1",
       "status": "draft"
     }
   }
   ```

   What to read in it:

   - The task shown, `task:verify`, depends on `task:implement` and closes with two checks. The
     check `parser-cases` covers both acceptance criteria of the specification.
   - `order` is the order the engine computed from the dependencies: design, implement, verify,
     review.
   - `"status": "draft"` means the plan passed validation. It is not approved and nothing has run.
   - The top-level `id` is the digest of the stored plan. `workflow start --plan` takes it.

## Revising a plan

A plan is never edited. To change it, write a new input whose `previous` is the `id` of the plan
being revised and whose `reason` says why, prepare again, bind a reply to the new request digest,
and generate. The result keeps the reference to its predecessor, and its `diff` lists the tasks
added, changed, removed and invalidated. Earlier plans and their evidence stay in the store.

## What can go wrong

**The input still has the placeholder.** Running `plan prepare` with the file as it is in this
folder:

```console
$ brainiac plan prepare --root /tmp/demo/work --run demo --store /tmp/demo/store \
    --file examples/task-plans/parser-input.json
{
  "error": "artifact_unavailable",
  "schema": "brainiac-diagnostic/v1"
}
```

The store has no specification named by 64 zeros.

| Code | Exit | Cause | What to do |
|---|---|---|---|
| `artifact_unavailable` | 2 | `specification` (or `previous`) names something that is not in the store. | Use the `id` from `spec plan`, and the same `--store`. |
| `reasoning_request_mismatch` | 2 | The script's `request` is not the digest of the prepared request. | Copy the `requestDigest` from `plan prepare` into the script. |
| `untrusted_feature_input` | 2 | The input file is inside the target repository or the folder that holds the workspaces. | Keep the operator's files outside both. |
| `previous_plan_not_ready` | 2 | `previous` names a plan result whose status is not `draft`. | Revise a plan that passed validation. |
| status `invalid_output` | 3 | The reply could not be decoded or failed validation; `report.diagnostic` names the reason. | Fix the reply, or answer the open points of the specification first. |

## What these files do not show

The reply is written by hand. It is not evidence that a model plans well, that the code is
correct, or that a review happened.

**Read next:** [supervisor](../supervisor/README.md) to start a workflow from the plan, and
[planning](../../docs/engine/planning.md) for every field and every validation rule.
