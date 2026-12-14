# Supervisor examples

**Who this is for:** someone who has a task plan and wants to run it as a workflow with
`brainiac workflow`, one supervised step at a time.

This folder holds the operator's input files for the workflow commands: one packet that records a
design, and the decision files for retry, repair, cancellation and review. This page starts a
workflow from a plan, runs its first task with the packet from this folder, and explains what each
of the other files is for. It continues from [the task-plan examples](../task-plans/README.md):
you need the `id` that `plan generate` printed there.

## Terms

| Term | Meaning |
|---|---|
| Supervisor | The part of the engine that owns one run: it holds the workspace and the journal, picks the next task, performs one action and records the result. |
| Journal | A directory with a SQLite database that records every attempt before and after it runs, and the workflow's state. Named with `--journal`. |
| Sequence | A counter that grows with every change of the workflow's state. An input file names the sequence it was written for. |
| Guard | The engine's statement of what may happen next, for example `ready` with a task, or `retry_required`. |
| Ticket | What `workflow next` returns: the selected task and the sequence it is valid for. |
| Packet | The operator's input to `workflow step` (`brainiac-workflow-packet/v1`): the sequence, the task, one action, and the work for that action (design text, a patch or a check). |
| Action | One typed operation with its declared effects, resources and time limit. |
| Grant | A file written by the operator that allows one exact action, named by the action's digest. |
| Candidate | The current content of the workspace's source, identified by one digest. |
| Review grant | The operator's statement that a review was done in a session separate from the author's. Different from a grant for an action. |

## Why every step needs three things to agree

The supervisor acts for the operator, on a real working copy, with real tools. Before it does
anything it requires three independent statements to agree:

1. **The workflow** says which task is next and at which sequence.
2. **The packet** names that task and that sequence, and carries an action based on the current
   candidate and configuration.
3. **The grant** names the digest of exactly that action.

If any of the three is out of date, the step is refused. A packet written for an earlier state
cannot be replayed, and a grant for one action cannot be used for another.

## The files

| File | What it is | Used by |
|---|---|---|
| `design-packet.json` | A packet for the task `task:design`: the action `record-design/v1` and the design text to store. Its run, candidate and configuration are placeholders. | `workflow step --file` |
| `retry.json` | A retry decision: the sequence, the task, the failure class (`authority`) and a reason. | `workflow retry --file` |
| `repair.json` | A repair decision: the sequence and a reason. | `workflow repair --file` |
| `cancel.json` | A cancellation: the sequence and a reason. | `workflow cancel --file` |
| `review-input.json` | The reviewer's scripted reply, as one script encoded in a JSON string, and a time limit. The script's `request` is a placeholder. | `workflow review --file` |
| `review-draft.json` | The review reply inside that script, as a readable file: a summary, findings and uncertainty. Observations only. | for reading |
| `review-grant.json` | A review grant with a placeholder request digest and an expiry of 0. | `workflow review --grant` |
| `review-dispositions.json` | Dispositions for the findings of one review: here, finding `F1` dismissed with a rationale. The `receipt` is a placeholder. | `workflow review-dispose --file`, `workflow disposition-digest --file` |
| `review-disposition-grant.json` | A review grant that also names the digest of the dispositions it allows. | `workflow review-dispose --grant` |

No grant for an action is in this folder. A grant names your run's candidate and your action's
digest, so it cannot be prepared ahead. Its fields are described in
[authority and policy](../../docs/engine/authority-and-policy.md).

## Try it

The outputs below continue the run `demo` from the task-plan examples. `/tmp/demo` stands for the
folder that holds the store, the workspaces, the journal and the operator's files. The journal
directory `/tmp/demo/journal` was created empty and opened once with `brainiac journal recover`
before these commands. Your digests, generations and times will differ.

1. Start the workflow from the plan:

   ```console
   $ brainiac workflow start --root /tmp/demo/work --run demo --journal /tmp/demo/journal \
       --store /tmp/demo/store --plan d5aefa57a2ba2c729d24f7f455a4c3c1eb7b90380cc95a25bda8fef12cfdf97f
   {
     "generation": 3,
     "guard": {
       "kind": "ready",
       "task": "task:design"
     },
     "schema": "brainiac-workflow-report/v1",
     "sequence": 1,
       …
       "run": "run:demo",
       "schema": "brainiac-workflow-state/v1",
       "startedMs": 1797250000225,
       "stop": null,
       "wallLimitMs": 1800000
     }
   }
   ```

   The guard says the task `task:design` is ready, at sequence 1.

2. Ask what to do next:

   ```console
   $ brainiac workflow next --root /tmp/demo/work --run demo --journal /tmp/demo/journal --store /tmp/demo/store
   {
     "request": {
       "apiVersion": "brainiac-reasoning-request/v1",
       …
       "purpose": "act",
       "run": "run:demo",
       "task": "task:design"
     },
     "requestDigest": "4417bd93e11aa454508d4f3a4494149d9869f5ac4405f5a9d706096857ed3cad",
     "schema": "brainiac-workflow-next/v1",
     "ticket": {
       "generation": 4,
       "plan": "d5aefa57a2ba2c729d24f7f455a4c3c1eb7b90380cc95a25bda8fef12cfdf97f",
       "sequence": 1,
       "task": "task:design"
     }
   }
   ```

   `request` is the reasoning request for this task: what a model would be asked. With a model or
   a script, the reply is a proposal. Here the operator supplies the action directly.

3. Copy the packet and fill in the placeholders:

   ```bash
   cp examples/supervisor/design-packet.json /tmp/demo/host/design-packet.json
   ```

   In the copy, set `action.proposal.run` to `run:demo`, `action.proposal.snapshot` to the
   candidate digest (`candidate inspect` prints it) and `action.configuration` to the
   configuration digest (`snapshot capture` printed it as `configurationSha256`). `sequence` and
   `task` already match step 2.

4. Compute the digest of the action. It is the SHA-256 of the packet's `action` object written as
   compact JSON with sorted keys:

   ```console
   $ cd /tmp/demo && python3 -I -c "
   import hashlib, json
   action = json.load(open('host/design-packet.json'))['action']
   text = json.dumps(action, sort_keys=True, separators=(',', ':'), ensure_ascii=False)
   print(hashlib.sha256(text.encode()).hexdigest())"
   f0beb9818b227af188837e92f8811cdf00659c794f9c35be77b10bafbd15e210
   ```

5. Write the grant `/tmp/demo/host/design-grant.json`. It names that `action_digest`, the same
   candidate, configuration and run, an expiry in the future, and four scopes (`host`, `project`,
   `run`, `backend`) that each allow the effect `export_evidence` on the resource
   `evidence`/`design` with a time limit of at least 1000 ms. The field list and a complete
   example are in [authority and policy](../../docs/engine/authority-and-policy.md#the-grant).

6. Run the step:

   ```console
   $ brainiac workflow step --root /tmp/demo/work --run demo --journal /tmp/demo/journal \
       --store /tmp/demo/store --file /tmp/demo/host/design-packet.json --grant /tmp/demo/host/design-grant.json
   {
     "schema": "brainiac-workflow-step/v1",
     "workflow": {
       "generation": 7,
       "guard": {
         "kind": "ready",
         "task": "task:implement"
       },
       "schema": "brainiac-workflow-report/v1",
       "sequence": 3,
         …
         "progress": {
           "task:design": {
             "attemptStartedMs": 1797250020796,
             "checks": {},
             "failure": null,
             "lastAttempt": "attempt:wf-204e5e68807bb7702456a1f067bdefe8e4b1e2eeeda0e6bf",
             "outputs": [
               "attempt:wf-204e5e68807bb7702456a1f067bdefe8e4b1e2eeeda0e6bf"
             ],
             "reservedMs": 1000,
             "status": "satisfied",
             "steps": 1,
             "tries": 1
   …
   ```

   The design text is stored as an artifact and the attempt is in the journal. `task:design` is
   `satisfied` and the guard moved on to `task:implement`, at sequence 3. The stored design is
   unreviewed text. It approves nothing.

The next packets carry a patch (for `task:implement`) and checks (for `task:verify`). A check runs
project code, so its grant also needs `"reviewed_command": true`. The whole run is in
[run the offline loop](../../docs/guides/run-the-offline-loop.md).

## The decision files

Each of these files is written for one moment of a run. Used at any other moment it is refused,
which you can see with the run above (it is at sequence 3, with nothing failed):

| Command with the file from this folder | Result | Why |
|---|---|---|
| `workflow cancel --file examples/supervisor/cancel.json` | `stale_workflow_cursor` | The file says sequence 7. |
| `workflow repair --file examples/supervisor/repair.json` | `stale_workflow_cursor` | The file says sequence 7. |
| `workflow retry --file examples/supervisor/retry.json` | `retry_not_eligible` | The guard is not `retry_required` for that task and failure class. |
| `workflow diagnose` | `repair_not_eligible` | The guard is not `retry_required` with a failed check. |
| `workflow review-prepare` | `review_not_eligible` | The guard is not `review_required` or `review_blocked`. |

To use one for real, set `sequence` to the value `workflow status` prints and write your own
reason.

The review files work like the script and grant files elsewhere. `workflow review-prepare` prints
a `requestDigest`. The script inside `review-input.json` must name it in `steps[0].request`, and
`review-grant.json` must name it in `request` with an expiry in the future. To dismiss a finding,
`review-dispositions.json` names the review's receipt, and its grant names the digest of the
dispositions:

```console
$ brainiac workflow disposition-digest --file examples/supervisor/review-dispositions.json
{
  "digest": "31dde44d7be2a4e21dae57c165b3d9a83e2b1711672cbf054eb826876c9c85e7",
  "schema": "brainiac-review-disposition-digest/v1"
}
```

A review grant states who reviewed. The session names inside a model's reply state nothing.

## What can go wrong

**The packet was not filled in.** Running step 6 with the packet as it is in this folder:

```console
$ brainiac workflow step --root /tmp/demo/work --run demo --journal /tmp/demo/journal \
    --store /tmp/demo/store --file examples/supervisor/design-packet.json --grant /tmp/demo/host/design-grant.json
{
  "error": "operator_action_mismatch",
  "schema": "brainiac-diagnostic/v1"
}
```

The grant names the digest of the filled-in action. The action in this file has other values, so
its digest is different.

| Code | Exit | Cause | What to do |
|---|---|---|---|
| `workflow_not_started` | 2 | A workflow command ran before `workflow start` on this run and journal. | Start the workflow with a plan's `id`. |
| `operator_action_mismatch` | 2 | The grant's `action_digest` is not the digest of the packet's action. | Recompute the digest after every change to the packet and write a grant for it. |
| `stale_workflow_cursor` | 2 | The file's `sequence` is not the workflow's current sequence. | Read the sequence from `workflow status`. |
| `untrusted_workflow_input` | 2 | The packet or decision file is inside the target repository, the workspace root or the journal. | Keep the operator's files outside all three. |
| `governance_not_configured` | 2 | `workflow complete` or `workflow export` ran on a snapshot whose Blueprint names no verification profile. The `*-native-planning` Blueprints have none. | Capture with a Blueprint that sets `governance.checks`, such as `rust-governed-feature.json`. |
| `journal_busy`, `workspace_busy` | 2 | Another process owns the journal or the workspace. | Wait for it, or stop it. |

## What these files do not show

They do not run a feature by themselves and they call no provider. A workflow driven by a live
model is planned, not built (BRC-035).

**Read next:** [supervision and completion](../../docs/engine/supervision-and-completion.md) for
guards, recovery, repair and review in full, and
[authority and policy](../../docs/engine/authority-and-policy.md) for grants.
