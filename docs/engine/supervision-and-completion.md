# Supervision and completion

**Who this is for:** engineers who operate or extend the Brainiac engine and need to know how one
run moves from an accepted task plan to an exported result, and what stops it on the way.

This document covers the workflow supervisor: the `brainiac workflow` commands, the states of a run
and of its tasks, the files an operator hands to the supervisor (step packets, decision files,
review grants), the independent review, the completion rule and the export. After reading it you can
read a workflow report, decide which command is allowed next, write each input file, and act on
every refusal the supervisor returns.

## The problem

A task plan says what must be done: design, implement, verify, review. Something has to decide
which task runs now, check that a proposed action belongs to that task, and remember what happened
when the process dies between two commands. If a model made those decisions, a model could skip the
tests, approve its own work or declare the feature finished. If nothing remembered them, a crash in
the middle of a build would leave nobody knowing whether the build ran.

The supervisor is the part of the engine that makes these decisions. It follows four rules:

1. **The host schedules.** The supervisor picks the next task from the plan. A model, a script or an
   operator can only propose work for that task.
2. **Intent is saved before an effect, and the result after it.** A crash leaves a record that says
   exactly how far the action got.
3. **Evidence belongs to one exact source state.** A patch changes the source, so every earlier
   check and review stops counting.
4. **Completion is computed, never claimed.** `verified` is the result of a rule applied to recorded
   evidence. No reply from a model can set it.

## Terms

| Term | Meaning |
|---|---|
| Digest | 64 lowercase hexadecimal characters: the SHA-256 of some bytes. |
| Canonical digest | The SHA-256 of a JSON value written compactly with the keys of every object sorted. Array order is kept. `jq -cSj . FILE \| shasum -a 256` computes it. |
| Store | A directory of immutable files, each named by the digest of its bytes. |
| Workspace | The per-run copy of a snapshot under `<root>/<run>/`. See [snapshots-workspaces-evidence.md](snapshots-workspaces-evidence.md). |
| Lease | Exclusive ownership of one workspace by one process, held through a file lock. |
| Candidate | The current content of the workspace `source` area, identified by the candidate digest. |
| Journal | A directory with a SQLite database (`state.db`) that records every action attempt, and an `artifacts` store that holds the evidence. |
| Attempt | One recorded try of one action. Its states are `prepared`, `running`, `succeeded`, `failed`, `cancelled`, `rejected` and `outcome_unknown`. |
| Evidence | A stored record of what an attempt observed, bound to the candidate, the configuration and the tool. |
| Task plan | The stored result of `plan generate`: tasks with a role, dependencies, a budget and checks. See [planning.md](planning.md). |
| Resolved action | The exact action offered for admission: proposal, configuration, tool digest, artifact digest, resources and timeout. See [authority-and-policy.md](authority-and-policy.md). |
| Operator grant | A JSON file written by the operator that allows one resolved action, named by its canonical digest. |
| Supervisor | The owner of one workspace lease and one journal for the life of one process. |
| Workflow state | The supervisor's saved record for a run: `brainiac-workflow-state/v1`. |
| Sequence | The number of the latest saved workflow state. It is also called the cursor. Every saved change adds one. |
| Generation | A counter in the journal that grows each time a process opens the journal. It makes tickets from an older process invalid. |
| Guard | The supervisor's answer to "what may happen now": one of nine kinds, for example `ready` or `review_required`. |
| Step packet | The file given to `workflow step`: one resolved action plus the work to do for the selected task. |
| Decision file | A small file that records an operator decision: retry, repair or cancel. |
| Review grant | A JSON file written by the host that attests a review was done in a session separate from the implementation. |
| Receipt | The digest of a stored review record. |
| Delivery bundle | The file written by `workflow export`: `brainiac-delivery/v1`. |

## The commands

All commands except the last two take `--root DIR --run ID --journal DIR --store DIR`: the
workspace root, the run name, the journal directory and the snapshot store.

| Command | Extra options | What it does |
|---|---|---|
| `workflow start` | `--plan SHA256` | Activates a task plan for the run. |
| `workflow status` | | Prints the workflow report: state and guard. |
| `workflow next` | | Prints the selected task, a ticket and the reasoning request for it. |
| `workflow step` | `--file PACKET --grant FILE` | Runs one action for the selected task. |
| `workflow retry` | `--file DECISION` | Reopens a failed task for another try. |
| `workflow diagnose` | | Prints the diagnosis of the current failed build or test. |
| `workflow repair` | `--file DECISION` | Opens a repair cycle for the current failed build or test. |
| `workflow cancel` | `--file DECISION` | Stops the run. |
| `workflow review-prepare` | | Prints the review request and its digest. |
| `workflow review` | `--file INPUT --grant FILE` | Runs one review turn and records the review. |
| `workflow review-dispose` | `--file INPUT --grant FILE` | Dismisses findings of the current review. |
| `workflow complete` | | Prints the completion report. |
| `workflow export` | | Writes the delivery bundle and prints its receipt. |
| `workflow review-schema` | none | Prints the JSON schema of a review draft (`schemas/review-draft-v1.json`). |
| `workflow disposition-digest` | `--file DISPOSITIONS` only | Prints the digest that binds a set of dispositions. |

The examples below shorten the four common options with a shell function. The outputs come from a
run named `sup`, prepared as in [the offline loop guide](../guides/run-the-offline-loop.md).

```bash
# wf OP ARGS runs `brainiac workflow OP` with the four common options, then ARGS.
wf() { op=$1; shift; brainiac workflow "$op" --root work --run sup --journal journal --store store "$@"; }  # OP: start|status|next|step|…
```

## What the supervisor owns

Each `workflow` command opens a supervisor, does one thing and exits. Opening does this, in order:

1. Claims the workspace lease. A second process that asks for the same run gets `workspace_busy`.
2. Checks that the journal and the store are not inside the workspace root or the project, and not
   inside each other (`overlapping_supervisor_state`).
3. Opens the journal. A journal that another process holds gives `journal_busy`. Opening adds one
   to the generation.
4. Binds the workspace to this journal. The first open writes the journal path into the workspace;
   a later open with a different journal gives `supervisor_journal_mismatch`.
5. Loads the workflow state for `run:<ID>` and checks it belongs to this run and configuration
   (`workflow_binding_mismatch`).
6. Recovers interrupted work (see [Crash recovery](#crash-recovery-and-cancellation)).

Every change to the workflow state is saved with the sequence the supervisor last read. If the
stored sequence is different, the save fails with `stale_workflow_cursor`. After a failed save the
supervisor refuses everything with `workflow_reload_required` until the process restarts. This is
why decision files and step packets carry a `sequence`: they prove the operator looked at the
current state.

## The workflow report

`workflow status` prints `brainiac-workflow-report/v1`. Most other commands print the same report
after they act.

```console
$ wf status | jq -c '{sequence, guard}'
{"sequence":3,"guard":{"failure":"authority","kind":"retry_required","task":"task:design"}}
```

| Field | Meaning |
|---|---|
| `generation` | Journal generation of this process. |
| `sequence` | The cursor. Copy it into the next decision file or packet. |
| `guard` | What may happen now. See the next section. |
| `state.plan`, `state.epoch` | The active plan digest and how many plans this run has activated. |
| `state.candidate`, `state.configuration` | The source state and frozen configuration the run expects. |
| `state.startedMs`, `state.wallLimitMs`, `state.reservedMs` | Run start, run time limit and time already reserved by actions, in milliseconds. |
| `state.progress` | One entry per task: `status`, `tries`, `steps`, `reservedMs`, `attemptStartedMs`, `failure`, `outputs`, `checks`, `lastAttempt`. |
| `state.pending` | The action whose intent is saved and whose result is not yet folded in, or `null`. |
| `state.stop` | The stop reason, or `null`. |
| `state.repair`, `state.repairs` | The open repair cycle, and the history of all repair cycles of the run. |
| `state.reviews` | Task id to the receipt of its current review record. |
| `state.lastTransition` | The last saved change: `activate`, `dispatch_intent`, `dispatch_result`, `outcome_unknown`, `invalid_reasoning`, `retry`, `repair_started`, `stop_requested`, `cancel`, `reasoning_intent`, `reasoning_result`, `reasoning_failure` or `review_recorded`. |

## The guard: nine run states

The guard is computed from the saved state and the journal each time. It is never stored and no
input file can set it. The supervisor tests the conditions in this order and returns the first that
holds:

| Order | Guard | Holds when | Leaves by |
|---|---|---|---|
| 1 | `reconciliation_required` | An attempt is `running` or `outcome_unknown`, or an action is pending. `attempts` lists the attempt ids. | Reconciling the attempt (next process start, or `patch reconcile`). |
| 2 | `stopped` | `state.stop` is set. `reason` gives it. | Nothing. A stopped run stays stopped. |
| 3 | `budget_exhausted` | The run's wall time has passed, or reservations reached the run limit. | Nothing for the run limit. |
| 4 | `retry_required` | The first open task is `failed`, `waiting_authority` or `cancelled`. `failure` gives the class. | `workflow retry`, or `workflow repair` for a failed build or test. |
| 5 | `review_required` | The first open task has the reviewer role and no review is recorded. | `workflow review`. |
| 6 | `review_blocked` | A review is recorded and it has open findings or uncertainty. `receipt` names it. | `workflow review-dispose` for findings; a new `workflow review` for uncertainty, once every finding has a disposition; a revised plan (`workflow start --plan`) when the finding is a real defect. |
| 7 | `unsupported_check` | The task declares a check kind other than `build`, `behavior-tests`, `review` and `requirement-coverage`. | A revised plan. |
| 8 | `budget_exhausted` | The task's wall time has passed, it used 64 steps, or its reservations reached the task limit. | A revised plan. |
| 9 | `ready` | The first open task can take work. `task` names it. | `workflow step`. |
| 10 | `tasks_satisfied` | Every task is satisfied. | `workflow complete`, `workflow export`. |

Between 2 and 3 the supervisor compares the workspace candidate with `state.candidate`. A
difference is not a guard: every command fails with `workflow_candidate_drift` until the source is
put back. Only a patch applied through `workflow step` may change the candidate.

"The first open task" means the first task in plan order that is not satisfied and whose
dependencies are all satisfied. A failed task is never skipped in favour of a later one.

`tasks_satisfied` means the scheduler has nothing left to dispatch. It does not mean the feature is
verified. That is the job of `workflow complete`.

## Tasks: status, roles and what satisfies them

A task's `status` is `pending`, `running`, `satisfied`, `failed`, `waiting_authority` or
`cancelled`. Its `failure` class, when set, is one of:

| Failure | Set when | Cleared by |
|---|---|---|
| `authority` | Policy rejected the action (attempt `rejected`). Task status `waiting_authority`. | `retry` |
| `check_failed` | The command or check ran and failed (attempt `failed`). | `repair` for a build or test check; `retry` otherwise |
| `preflight` | The action was refused before any attempt was recorded. | `retry` |
| `interrupted_before_dispatch` | The process died after saving intent and before recording an attempt. | `retry` |
| `reasoning` | A scripted turn did not propose the packet's action, or a reasoning reply was invalid. | `retry` |
| `cancelled` | The action was cancelled. When the operator or a signal cancelled it, the run is also stopped. When recovery cancelled an attempt that was still `prepared` (nothing ran), the run is not stopped. | Nothing for a stopped run; `retry` after a recovery cancellation |

The role of the selected task decides which work a step packet may carry:

| Role | Accepted work | Recorded as | The task is satisfied when |
|---|---|---|---|
| `designer` | `design` | `design` | The design text is stored as evidence. |
| `implementer` | `patch` | `patch` | The patch is applied and the candidate equals the predicted one. |
| `tester` | `check`, `command` | `configure`, `build`, `behavior-tests`, `command` | Every check kind the task declares has a passing attempt for the current candidate. Only a `build` check and a `test` check count; a passing `configure` check or generic command does not. |
| `reviewer` | none; use `workflow review` | | A review is recorded that has no open finding and no uncertainty. |
| any task in a repair cycle | `patch` only | `repair-patch` | See [Repair](#repair-diagnose-and-repair). |

Any other pairing is refused with `task_operation_mismatch`.

A successful patch has three effects beyond its own task: `state.candidate` becomes the new
candidate, all recorded reviews are dropped, and every tester and reviewer task returns to `pending`
with its check results cleared. Earlier attempts stay in the journal, and they stop counting.

## The state machine

```text
                      workflow start
                            │
                            ▼
      ┌──────────────────► ready ─────────────────────────────────────────┐
      │                     │ workflow step                               │
      │      ┌──────────────┼────────────────┬──────────────────┐         │
      │      ▼              ▼                ▼                  ▼         │
      │   ready       retry_required   reconciliation      stopped        │
      │ (same or    (failure class)     _required        (cancelled,      │
      │  next task)        │                 │         deadline_exceeded, │
      │                    │                 │         repair_no_progress)│
      │   workflow retry   │   reconcile     │                            │
      ├────────────────────┤◄────────────────┘                            │
      │   workflow repair  │                                              │
      ├────────────────────┘ (or stopped: repair_repeat_failure,          │
      │                       repair_budget_exhausted)                    │
      │                                                                   │
      │        last tester task satisfied                                 │
      └── review_required ◄───────────────────────────────────────────────┘
                │ workflow review
                ├──────────────► review_blocked ──┐
                │                                 │ workflow review-dispose,
                ▼                                 │ or workflow review again
          tasks_satisfied ◄───────────────────────┘
                │ workflow complete ──► verified | incomplete | unresolved
                │ workflow export   ──► delivery bundle
   any state ── workflow cancel ──► stopped
```

The table gives the result of each command in each guard. A code in `monospace` is a refusal with
exit status 2 and no change to the state.

| Guard | `next` | `step` | `retry` | `diagnose`, `repair` | `review-prepare`, `review`, `review-dispose` | `cancel` |
|---|---|---|---|---|---|---|
| `ready` | Ticket and request | Dispatches; new guard depends on the result | `retry_not_eligible` | `repair_not_eligible` | `review_not_eligible` | → `stopped` |
| `retry_required` | `workflow_gate_waiting` | `workflow_gate_waiting` | → `ready` when task and class match | Build or test failure: → `ready` with a repair cycle, or → `stopped`. Other failures: `repair_not_eligible` | `review_not_eligible` | → `stopped` |
| `review_required` | `workflow_gate_waiting` | `workflow_gate_waiting` | `retry_not_eligible` | `repair_not_eligible` | `review` records a review: → `tasks_satisfied`, next `ready` task, or `review_blocked` | → `stopped` |
| `review_blocked` | `workflow_gate_waiting` | `workflow_gate_waiting` | `retry_not_eligible` | `repair_not_eligible` | `review-dispose`, or a new `review` when no finding is open: → as above | → `stopped` |
| `reconciliation_required` | `workflow_gate_waiting` | `workflow_gate_waiting` | `retry_not_eligible` | `repair_not_eligible` | `review_not_eligible` | Stop is saved; guard stays until reconciled |
| `budget_exhausted`, `unsupported_check` | `workflow_gate_waiting` | `workflow_gate_waiting` | `retry_not_eligible` | `repair_not_eligible` | `review_not_eligible` | → `stopped` |
| `tasks_satisfied` | `workflow_gate_waiting` | `workflow_gate_waiting` | `retry_not_eligible` | `repair_not_eligible` | `review_not_eligible` | → `stopped` |
| `stopped` | `workflow_gate_waiting` | `workflow_gate_waiting` | `retry_not_eligible` | `repair_not_eligible` | `review_not_eligible` | Stays `stopped` |

`status`, `complete` and `export` work in every guard. `start` works in every guard except
`stopped` (`workflow_stopped`).

### `workflow start`

`start` loads the plan result from the store and checks it again against the workspace: same run,
candidate, configuration, skill lock, required checks and limits as a fresh `plan prepare` would
produce. A plan made for an older candidate gives `stale_or_invalid_task_plan`.

- First activation: epoch 1, every task `pending`, the run clock starts, and the run limit is the
  plan's `wallTimeSeconds`.
- The same plan again: no change; the report is printed.
- A different plan: it must be a revision whose `previous` is the active plan, with the same plan
  input id and run, and no action may be pending (`workflow_revision_mismatch`). The epoch grows
  by one and **every** task returns to `pending`. The run clock, the reserved time and the repair
  history are kept.
- Any attempt in the journal that is `prepared`, `running` or `outcome_unknown` blocks activation
  (`unreconciled_or_active_action`).

## Step packets

A step packet (`brainiac-workflow-packet/v1`) is the only way to make the supervisor act on the
workspace. It has six fields and no others:

| Field | Meaning |
|---|---|
| `apiVersion` | `brainiac-workflow-packet/v1` |
| `sequence` | The current cursor. |
| `task` | The selected task, as `workflow next` reports it. |
| `action` | The resolved action. Its `proposal.task`, `proposal.run`, `proposal.snapshot` (the current candidate) and `configuration` must match the run. |
| `work` | Exactly one of `{"design": {"content": TEXT}}`, `{"patch": PATCH}`, `{"check": CHECK}`, `{"command": COMMAND}`. |
| `script` | `null`, or one complete `brainiac-script/v1` document as a JSON string with exactly one step. |

The packet and the grant must be files outside the workspace root, the project and the journal
(`untrusted_workflow_input`). `examples/supervisor/design-packet.json` is a design packet with
placeholder digests.

`workflow step --file PACKET --grant GRANT` runs these checks before anything is saved:

1. The grant's `action_digest` equals the canonical digest of `action` (`operator_action_mismatch`).
2. For `check` and `command` work the grant has `reviewed_command: true`
   (`command_review_required`).
3. The guard is `ready` (`workflow_gate_waiting`).
4. The packet names the current sequence, task, run, candidate and configuration
   (`workflow_packet_mismatch`).
5. The work fits the task's role (`task_operation_mismatch`, `repair_patch_required`); design text
   has 1 to 16,384 bytes (`invalid_design`).
6. The serialized work has at most 65,536 bytes and contains no known secret pattern and no string
   from the grant's `redactions` (`sensitive_or_oversized_work`).
7. `action.timeout_ms` is above zero and fits in what is left of the task budget and the run budget,
   by elapsed time and by reserved time (`workflow_budget_exceeded`).
8. The action id was never used in this run (`workflow_action_already_used`).

If `script` is present, the supervisor builds the reasoning request for the task (the one
`workflow next` prints) and replays the script against it. A script bound to another request digest
fails with `reasoning_request_mismatch` and nothing is saved. A script whose reply is not an action
proposal equal to `action.proposal` marks the task failed with class `reasoning` and prints
`"status": "invalid_reasoning"`. A script never grants anything: the same grant is still required.

Then the supervisor reserves the timeout, saves the intent (`dispatch_intent`), runs the work
through the ordinary policy-checked executors, and folds the result in (`dispatch_result`). One
step therefore adds two to the sequence. The attempt id is `attempt:wf-` plus 48 hexadecimal
characters derived from the run, the epoch and the sequence.

| Attempt after the work | Task becomes | Guard |
|---|---|---|
| `succeeded` | `satisfied`, or `pending` if a tester still lacks a check kind | `ready`, `review_required` or `tasks_satisfied` |
| `rejected` by policy | `waiting_authority`, failure `authority` | `retry_required` |
| `failed` | `failed`, failure `check_failed` | `retry_required` |
| `cancelled` | `cancelled`, failure `cancelled`; run stopped | `stopped` |
| none, with an error | `failed`, failure `preflight` | `retry_required` |
| `running` or `outcome_unknown` | unchanged; `state.pending` stays | `reconciliation_required` |

A command or check whose recorded result says it was cancelled stops the run with reason
`cancelled`; one that timed out stops it with `deadline_exceeded`.

A grant that is revoked is a real example of the second row. The step exits with status 3:

```console
$ wf step --file host/design-1-packet.json --grant host/design-1-revoked.json | jq '{schema, guard: .workflow.guard, sequence: .workflow.sequence, last: .workflow.state.lastTransition}'
{
  "schema": "brainiac-workflow-step/v1",
  "guard": {
    "failure": "authority",
    "kind": "retry_required",
    "task": "task:design"
  },
  "sequence": 3,
  "last": {
    "attempt": "attempt:wf-8a861b82ad9518f9483300bbba95de75ca2c5a95f25dbb60",
    "diagnostic": "host_grant_inactive",
    "failure": "authority",
    "kind": "dispatch_result",
    "status": "waiting_authority",
    "task": "task:design"
  }
}
```

## Decision files

A decision file records that an operator chose something while looking at a given cursor. It
grants no effect. Like packets, it must lie outside the workspace root, the project and the
journal. `reason` must be non-blank, at most 2,048 bytes, and free of known secret patterns.

| Command | Fields | Fixture |
|---|---|---|
| `workflow retry` | `sequence`, `task`, `failure`, `reason` | `examples/supervisor/retry.json` |
| `workflow repair` | `sequence`, `reason` | `examples/supervisor/repair.json` |
| `workflow cancel` | `sequence`, `reason` | `examples/supervisor/cancel.json` |

### Retry

`retry` needs the guard to be `retry_required` for exactly the named `task` and `failure` class.
It adds one to the task's `tries`, sets the task back to `pending`, clears its check results and
resets its time budget. `tries` starts at 1 and may not pass the task's `maxAttempts`
(`task_retry_limit`). A retry never clears an unknown outcome and never revives a stopped run.

The run from the previous section continues with the fixture file, unchanged, because its cursor
happens to be 3:

```console
$ cp bundle/supervisor/retry.json host/retry.json
$ cat host/retry.json
{
  "sequence": 3,
  "task": "task:design",
  "failure": "authority",
  "reason": "The operator has supplied a current grant for the exact action."
}
$ wf retry --file host/retry.json | jq '{guard, sequence, last: .state.lastTransition, tries: .state.progress["task:design"].tries}'
{
  "guard": {
    "kind": "ready",
    "task": "task:design"
  },
  "sequence": 4,
  "last": {
    "failure": "authority",
    "kind": "retry",
    "reason": "The operator has supplied a current grant for the exact action.",
    "task": "task:design"
  },
  "tries": 2
}
```

The next packet needs a new action id: the rejected one is recorded and may not be reused.

### Repair: diagnose and repair

A failed `build` or `test` check cannot be retried. The source is wrong, so running the same check
again proves nothing:

```console
$ wf retry --file host/retry-tests.json
{
  "error": "repair_required",
  "schema": "brainiac-diagnostic/v1"
}
```

`workflow diagnose` reads the failed attempt from the journal, verifies its evidence, and prints
`brainiac-repair-diagnosis/v1`. It changes nothing.

```console
$ wf diagnose | jq 'del(.stdout, .stderr)'
{
  "attempt": "attempt:wf-2c368d4a45ab070b9c8d9f675a3b3913c3fe65945d4a0549",
  "candidate": "9b9949122df66f216abee906f596947f69d644aaadbf1e65549a32c986b5a554",
  "class": "tests_failed",
  "evidence": "e70e6da67474a00422de26f03a1788be0f3c32beb7c13456693256e2a7fe7ceb",
  "limit": "2048 characters per stream; full immutable evidence retained",
  "schema": "brainiac-repair-diagnosis/v1",
  "signature": "4bbbc342da89f6cb7ca46d345e503ee0cc57a397861868db3835e04568bd5780",
  "task": "task:verify"
}
```

The two fields left out here, `stdout` and `stderr`, hold the first 2,048 characters of each output
stream of the failed check. The complete output stays in the evidence named by `evidence`.

`class` is `compile_failed`, `tests_failed` or `no_tests`. Any other check status, for example a
missing dependency, gives `failure_requires_host_intervention`. Evidence whose captured output was
redacted or cut at the output limit gives `incomplete_failure_evidence`: a repair is never driven
by partial output. `signature` is a digest of the task id, the class, the check phase and the exit
code.

`workflow repair --file DECISION` takes the diagnosis and decides:

| Condition | Result |
|---|---|
| The same task already had a repair with the same `signature` | Run stopped: `repair_repeat_failure` |
| The run already had `repairLimit` repairs, or the task's `tries` reached `maxAttempts` | Run stopped: `repair_budget_exhausted` |
| Otherwise | A repair cycle opens: the task returns to `pending` with `tries` plus one |

The signature is coarse on purpose. Two different defects with the same class, phase and exit code
look the same and stop the run rather than spend another cycle.

```console
$ wf repair --file host/repair.json | jq '{guard, sequence, repair: .state.repair, tries: .state.progress["task:verify"].tries}'
{
  "guard": {
    "kind": "ready",
    "task": "task:verify"
  },
  "sequence": 13,
  "repair": {
    "patchPending": true,
    "task": "task:verify"
  },
  "tries": 2
}
```

While `patchPending` is true the tester task accepts one thing: a packet with `task` set to the
tester task and `patch` work. Anything else is refused:

```console
$ wf step --file host/build-x-packet.json --grant host/build-x-grant.json
{
  "error": "repair_patch_required",
  "schema": "brainiac-diagnostic/v1"
}
```

The reasoning request printed by `workflow next` now selects the implementer skills and carries the
diagnosis as an extra context item. After the repair patch succeeds, every check must pass again on
the new candidate. A repair patch that leaves the candidate unchanged stops the run with
`repair_no_progress`. The cycle closes when the tester task is satisfied.

### Cancel

`cancel` saves the stop reason `cancelled` and the operator's text. It works in any guard, on a run
that no other process owns. A process that is running a step or a review holds the lease; send it
`SIGINT` or `SIGTERM` instead (see below).

```console
$ wf cancel --file host/cancel.json | jq '{sequence, guard, last: .state.lastTransition}'
{
  "sequence": 24,
  "guard": {
    "kind": "stopped",
    "reason": "cancelled"
  },
  "last": {
    "kind": "cancel",
    "reason": "Operator stopped this run; retain evidence and reconcile any outstanding effects."
  }
}
```

Stop reasons are `cancelled`, `deadline_exceeded`, `reasoning_interrupted`, `repair_no_progress`,
`repair_repeat_failure` and `repair_budget_exhausted`. No command clears a stop. Results that were
already recorded stay recorded.

## Budgets and limits

| Limit | Value | Refusal or effect |
|---|---|---|
| Run wall time | The plan's `wallTimeSeconds`, counted from the first `start`, including time between commands | Guard `budget_exhausted` |
| Task wall time | The task's `budget.wallTimeSeconds`, counted from the task's first step | Guard `budget_exhausted` |
| Reservation | Each step reserves `action.timeout_ms`; each review reserves its `timeout_ms` | `workflow_budget_exceeded` |
| Tries per task | `budget.maxAttempts` | `task_retry_limit`, `review_attempt_limit`, stop `repair_budget_exhausted` |
| Repairs per run | The Blueprint's `repairLimit` | Stop `repair_budget_exhausted` |
| Steps per task | 64 | Guard `budget_exhausted` |
| Saved states per run | 10,000 | `workflow_history_limit` |
| Workflow state size | 262,144 bytes | `workflow_history_limit` |
| Attempts in one journal | 1,024 | `journal_report_limit` |
| Input file size | 65,536 bytes | `input_limit`, `governance_input_limit` |
| Design text | 16,384 bytes | `invalid_design` |
| Review request | 16 context items of at most 4,096 bytes each, the skill texts included | `feature_context_limit` |
| Review record | 65,536 bytes | `review_record_limit` |
| Evidence copied into a delivery bundle | 8 MiB | `delivery_evidence_limit` |

There is no pause. A run that waits for a person keeps using its wall time.

## Independent review

A review must come from a different session than the implementation, see only the exact source and
the recorded check results, and never approve anything by itself. The supervisor enforces the parts
it can check and records the host's attestation for the part it cannot.

1. **`workflow review-prepare`** builds the review request: purpose `review`, the reviewer skills,
   every source file of the candidate as text, the specification, the task graph and the verified
   check results. It prints `requestDigest` and `request`. The request has no implementer
   transcript. A binary source file gives `review_binary_source_unsupported`. The request names the
   cursor, so its digest changes whenever the workflow state changes. Nothing is left out to make
   the request fit: a candidate whose source, specification, task graph and check results need more
   than 16 context items of 4,096 bytes gives `feature_context_limit`.
2. **The review grant** is a JSON file outside the workspace root, the project and the journal:

   | Field | Meaning |
   |---|---|
   | `issuer` | Who attests. 1 to 128 bytes. |
   | `reviewer_session`, `implementer_session` | Two different session labels (`review_independence_required`). |
   | `request` | The `requestDigest` from `review-prepare`. |
   | `expires_ms` | Expiry in Unix milliseconds. |
   | `disposition` | Optional. A disposition digest; only for `review-dispose`. |

   The engine cannot prove that the two sessions were separate. The grant is the operator's
   statement that they were, and it is stored inside the review record.
3. **`workflow review --file INPUT --grant GRANT`** takes `{"script": STRING, "timeout_ms": N}`
   where `script` is one `brainiac-script/v1` document with one step bound to the request digest.
   The reply must be a `review_draft` (`workflow review-schema` prints its schema): a `summary`, up
   to 32 `findings` (`id`, `path`, `line`, `description`, `recommendation`) and up to 16
   `uncertainty` strings. A draft has no field for an approval or a reviewer name; unknown fields
   are rejected. Each finding must point at an existing file and line of the candidate
   (`review_finding_path_missing`, `review_finding_line_missing`).
4. The supervisor stores `brainiac-independent-review/v1` in the journal's artifact store:
   candidate, configuration, request digest, grant, draft, dispositions, the attempt ids of the
   checks it saw, the stored request, and the receipt it replaces. The receipt is the digest of this
   record.

A review is **clear** when it has no uncertainty and every finding has a disposition. A clear
review satisfies the reviewer task. Otherwise the guard is `review_blocked` and names the receipt.

A second `workflow review` for the same task counts as a try: with `maxAttempts` 2, one re-review
is allowed (`review_attempt_limit`). Uncertainty can only be resolved this way.

A re-review cannot make a finding go away. While the recorded review of the current candidate has
a finding without a disposition, `workflow review` is refused with `review_findings_open`: a review
grant lets a reviewer observe, not settle. There are two ways on:

- **The finding is a false positive.** Dismiss it with `workflow review-dispose` and a disposition
  grant (next section).
- **The finding is a real defect.** No step is accepted while the guard is `review_blocked`
  (`workflow next` and `workflow step` answer `workflow_gate_waiting`), so the fix cannot be sent as
  a patch on the current plan. Activate a revised plan with `workflow start --plan` (see
  [`workflow start`](#workflow-start)): every task returns to `pending`, the implementer task applies
  the fixing patch, the patch changes the candidate and clears the review record, and the checks
  and the review run again on the new candidate. This route was established by reading the code;
  no test drives it end to end.

One gap remains and is recorded as finding W-5 in [the review](review-2026-12.md): a revised plan
clears the review record even when the candidate has not changed, so an operator who revises the
plan and then authorizes a patch that changes nothing can reach a new review without a disposition.
Each of those steps needs the operator's own authorization; a reviewer alone cannot do it.

### Dispositions are bound by digest

A disposition dismisses one finding as a false positive, with a rationale. A real defect is not
dismissed: it is fixed by a patch, which drops the review and requires fresh checks and a new
review.

The dispositions file is `{"receipt": RECEIPT, "dispositions": [{"finding": ID, "rationale":
TEXT}]}` with 1 to 32 entries. `workflow disposition-digest --file FILE` prints its binding: the
canonical digest of the array `["brainiac-review-disposition/v1", receipt, dispositions]`.

`workflow review-dispose` then requires a grant that

- names the **current** review request digest, so run `review-prepare` again after the review, and
- carries that binding in `disposition`.

A plain review grant gives `review_disposition_authority_required`. So does any change to the
receipt, a finding id or one character of a rationale after the host authorised the digest. A grant
that carries `disposition` cannot be used for `workflow review`
(`review_authority_scope_mismatch`). The result is a new review record that supersedes the old one.
The guide shows the whole sequence with real output.

## Completion

`workflow complete` prints `brainiac-completion/v1`. Its `status` is computed:

| Status | Rule | Exit |
|---|---|---|
| `unresolved` | An attempt of this run is `prepared`, `running` or `outcome_unknown`, or an action or a reasoning turn is pending. | 3 |
| `verified` | The guard is `tasks_satisfied`, **and** the verification report says every required check is satisfied, **and** requirement coverage is established. | 0 |
| `incomplete` | Anything else, including a stopped run. | 3 |

The verification report comes from the verification profile frozen in the snapshot (see
[actions-and-checks.md](actions-and-checks.md)). A Blueprint without `governance.checks` has no
profile, and `complete` and `export` fail with `governance_not_configured`.

Requirement coverage (`brainiac-requirement-coverage/v1`) requires all of the following. The first
failure is reported in `coverageDiagnostic`:

- The saved candidate equals the workspace candidate, nothing is pending and the run is not stopped
  (`coverage_stale_or_unresolved`).
- Every non-reviewer task is satisfied (`coverage_task_incomplete`).
- Every reviewer task has a clear review for the current candidate, and every check that review saw
  ran with the profile's toolchain (`review_missing`, `review_stale_or_blocked`,
  `review_toolchain_mismatch`).
- Every declared `build` and `behavior-tests` check maps to a passing attempt of the same task, with
  verified evidence for the current candidate (`coverage_check_missing`,
  `coverage_check_binding_mismatch`, `coverage_check_not_passed`).
- Every acceptance criterion of every mandatory requirement appears in the `acceptance` list of a
  check with passing evidence (`acceptance_evidence_missing`).
- No mandatory acceptance criterion uses the method `analysis`, and no `requirement-coverage` check
  lists acceptance ids (`analysis_evidence_unsupported`).

Coverage proves that each criterion is mapped to a check that passed. It does not prove that the
test really exercises the criterion.

## Export

`workflow export` computes completion, builds the delivery bundle, stores it in the journal's
artifact store and prints `brainiac-delivery-receipt/v1` with `status`, `id`, `path` and
`candidate`. The path is `<journal>/artifacts/<id>`. Export cannot write anywhere else, and it does
not touch the project, merge, publish or deploy.

The bundle (`brainiac-delivery/v1`) contains:

| Field | Content |
|---|---|
| `status`, `completion` | The completion status and the full completion report. |
| `snapshot`, `toolchain` | The snapshot id the run started from and the profile's toolchain digest. |
| `plan`, `specification` | The active plan and the stored specification. |
| `diff` | A unified diff in git format from the snapshot's files to the candidate. Each changed file is one whole-file hunk. |
| `changes` | Per changed path: the digest before, the full text after, the executable flag. |
| `reviews` | Task id to review receipt. |
| `attempts` | Every attempt of the run, including failed and rejected ones. |
| `artifacts` | Digest to bytes for the check documents, patch intents, resolved actions, evidence records, evidence payloads, review records and review requests. |
| `limitations` | Four fixed statements about what the bundle does not establish. |

An export of a run that is not verified still succeeds, labelled with its real status, and exits
with status 3:

```console
$ wf export | jq -c '{schema, status}'
{"schema":"brainiac-delivery-receipt/v1","status":"incomplete"}
```

Export refuses a changed file that is not UTF-8 text (`binary_export_unsupported`), any content
with a known secret pattern (`sensitive_export_content`), and a candidate that drifted
(`workflow_candidate_drift`). The bundle is at most 32 MiB. The store proves integrity by digest; it
is not a signature against a hostile host.

## Crash recovery and cancellation

Every process start reconciles what the previous process left, before it answers the command:

| What the journal shows | What recovery does |
|---|---|
| Saved intent, no attempt | Task `failed` with class `interrupted_before_dispatch`. Nothing ran. |
| Attempt `prepared` | Cancels the attempt. Nothing ran. The task becomes `cancelled` and waits for a retry decision. |
| Attempt `outcome_unknown` with a patch intent | Compares the candidate with the recorded before and after states. A match settles the attempt; a mixed tree stays unknown. |
| Attempt `outcome_unknown` with a process group | Checks whether the group still exists. An absent group settles the attempt as `cancelled`; a live group stays unknown. Recovery never sends a signal. |
| Terminal attempt, result not folded in | Verifies the evidence and folds the result in once. |
| A reasoning turn was pending | Run stopped with `reasoning_interrupted`. |

An attempt found `running` by a new journal owner is marked `outcome_unknown` when the journal is
opened. While anything is unknown the guard is `reconciliation_required` and nothing new is
dispatched. An unknown outcome is never retried and never counted as a success.

The recovery paths were not reproduced from the command line for this document. The tests in
`tests/support/supervisor_crash.rs` end a supervisor process at these points and check what the
next process finds. `tests/m2_loop.rs` covers cancellation and deadlines.

`workflow step` and `workflow review` install handlers for `SIGINT` and `SIGTERM` on macOS. A
signal sets a flag. The supervisor checks the flag before reasoning, before dispatch and after the
effect, passes it to the running process group, and saves the stop reason `cancelled`. A result that
was already recorded as successful stays successful. A review reply that arrives after the flag or
after the deadline is discarded.

## Exit codes

| Exit | Meaning |
|---|---|
| 0 | The report's guard is `ready` or `tasks_satisfied`; or `complete` and `export` reported `verified`; or an informational command (`next`, `diagnose`, `review-prepare`, `review-schema`, `disposition-digest`) succeeded. |
| 3 | The command worked and the run waits or is stopped: any other guard, or a completion status other than `verified`. The report is on standard output. |
| 2 | Refusal. Standard error has `{"schema": "brainiac-diagnostic/v1", "error": CODE}`. Nothing was changed, unless the table below says otherwise. |
| 1 | The output could not be written. |

## Refusals

| Code | Returned by | Meaning and what to do |
|---|---|---|
| `invalid_arguments` | all | An option is missing, repeated or unknown. Each command takes exactly the options listed above. |
| `invalid_workspace_root`, `invalid_journal_root`, `invalid_store` | all | The directory does not exist. Create it. |
| `unowned_workspace`, `workspace_not_ready` | all | The run has no workspace under this root, or it was cleaned. Run `workspace create`. |
| `workspace_busy`, `journal_busy` | all | Another process owns the run or the journal. Wait for it, or signal it. |
| `overlapping_supervisor_state` | all | The journal or the store lies inside the workspace root, the project or each other. Move it. |
| `supervisor_journal_mismatch` | all | The run is bound to another journal. Use the journal of the first `workflow` command. |
| `workflow_binding_mismatch`, `workflow_integrity_error`, `invalid_workflow_state` | all | The saved state belongs to another run or configuration, or is damaged. Do not edit `state.db`. |
| `workflow_not_started` | all but `start` | No plan is active. Run `workflow start`. |
| `workflow_candidate_drift` | all | A source file changed outside a supervised patch. Restore the file. |
| `workflow_output_unavailable` | all | Evidence of a satisfied task is missing or fails verification. Restore the journal's artifacts. |
| `workflow_reload_required` | library callers | A save failed. Start a new process. |
| `stale_owner` | all | A newer process took over the journal. Run the command again. |
| `artifact_unavailable`, `invalid_stored_plan`, `previous_plan_not_ready`, `missing_previous_plan` | `start` | `--plan` is not the id of a `draft` task-plan result in this store. Use the `id` printed by `plan generate`. |
| `stale_or_invalid_task_plan` | `start` | The plan was made for another candidate or configuration. Generate a new plan. |
| `workflow_revision_mismatch` | `start` | The new plan is not a revision of the active one, or an action is pending. |
| `unreconciled_or_active_action` | `start` | An attempt is not settled. Reconcile it first. |
| `workflow_stopped` | `start` | The run is stopped. Create a new workspace and run. |
| `workflow_epoch_limit` | `start` | The epoch counter is full. |
| `workflow_gate_waiting` | `next`, `step`, `review` | The guard is not `ready`, or a stop or pending work blocks reasoning. Read `workflow status`. |
| `untrusted_workflow_input` | `step`, `retry`, `repair`, `cancel`, `review`, `review-dispose` | An input file lies inside the workspace root, the project or the journal. Keep host files elsewhere. |
| `input_unreadable`, `input_limit`, `invalid_document` | same | The file is missing, larger than 65,536 bytes, nested too deeply, not JSON, or has a missing or unknown field. |
| `governance_input_limit`, `invalid_governance_document` | `step` | The same, for the packet. |
| `operator_action_mismatch` | `step` | The grant's `action_digest` is not the canonical digest of the packet's `action`. Write a grant for this action. |
| `command_review_required` | `step` | Check or command work needs `reviewed_command: true` in the grant. |
| `stale_dispatch_ticket`, `task_not_ready` | library callers | The ticket is from an older state or names another task. The CLI makes a fresh ticket itself. |
| `workflow_packet_mismatch` | `step` | The packet's version, sequence, task, run, candidate or configuration is not current. Rebuild it from `workflow next`. |
| `task_operation_mismatch` | `step` | The work kind does not fit the task's role. |
| `repair_patch_required` | `step` | A repair cycle is open: send a patch. |
| `invalid_design` | `step` | The design text is blank or longer than 16,384 bytes. |
| `sensitive_or_oversized_work` | `step` | The work is larger than 65,536 bytes or contains a secret pattern. |
| `workflow_budget_exceeded` | `step`, `review` | The timeout is zero or does not fit the remaining task or run budget. |
| `workflow_action_already_used` | `step` | The action id exists in the journal for this run. Choose a new id. |
| `workflow_script_turn_limit` | `step`, `review` | The script must have exactly one step. |
| `reasoning_request_mismatch` | `step` | The packet's script is bound to another request digest. Nothing was saved. Bind it to the `requestDigest` printed by `workflow next`. |
| `stale_workflow_cursor` | `retry`, `repair`, `cancel` | `sequence` is not the current cursor. Read `workflow status` and write the file again. |
| `invalid_retry_reason`, `invalid_repair_reason`, `invalid_cancel_reason` | `retry`, `repair`, `cancel` | The reason is blank, longer than 2,048 bytes or contains a secret pattern. |
| `retry_not_eligible` | `retry` | The guard is not `retry_required` for this task and failure class. |
| `repair_required` | `retry` | The failure is a build or test check. Use `diagnose` and `repair`. |
| `task_retry_limit` | `retry` | The task used all its `maxAttempts`. Revise the plan. |
| `repair_not_eligible` | `diagnose`, `repair` | The guard is not `retry_required` with class `check_failed`. |
| `repair_requires_failed_check`, `stale_failure`, `failure_not_recorded` | `diagnose`, `repair` | The last attempt is not a failed build or test check of the current candidate. |
| `missing_failure_evidence`, `incomplete_failure_evidence`, `invalid_failure_evidence` | `diagnose`, `repair` | The evidence is absent, redacted, truncated or damaged. A repair cannot start from it. |
| `failure_requires_host_intervention` | `diagnose`, `repair` | The check failed for a reason a patch cannot fix, such as a toolchain or dependency problem. |
| `review_not_eligible` | `review-prepare`, `review`, `review-dispose` | The guard is not `review_required` or `review_blocked`. |
| `review_binary_source_unsupported`, `sensitive_review_context` | same | A source file is not UTF-8 text, or the context contains a secret pattern. |
| `feature_context_limit` | same | The review request does not fit in 16 context items. The candidate is too large for a review in one request. |
| `review_evidence_unavailable`, `review_stale_evidence` | same | A check result is missing or belongs to another candidate. Run the checks again. |
| `review_independence_required` | `review`, `review-dispose` | The grant's labels are blank, too long or name the same session twice. |
| `review_authority_mismatch` | `review`, `review-dispose` | The grant names another request digest or has expired. Run `review-prepare` and write a new grant. |
| `review_authority_scope_mismatch` | `review` | The grant carries `disposition`. Use a plain review grant. |
| `review_attempt_limit` | `review` | The reviewer task used all its `maxAttempts`. |
| `review_findings_open` | `review` | The recorded review of this candidate has a finding without a disposition. Dismiss it with `review-dispose`, or, for a real defect, activate a revised plan and fix it with a patch. |
| `review_draft_required` | `review` | The reply was not a valid review draft, or the script is bound to another request digest. The turn is spent and the task is failed with class `reasoning`: use `retry`, then `review-prepare` again. |
| `review_candidate_drift` | `review` | The source changed during the review. |
| `review_finding_path_missing`, `review_finding_line_missing` | `review` | A finding points at a file or line that does not exist. The reasoning turn is used up; prepare again. |
| `review_record_limit` | `review`, `review-dispose` | The record is larger than 65,536 bytes. |
| `review_disposition_authority_required` | `review-dispose` | The grant's `disposition` is absent or is not the digest of exactly this file. |
| `stale_review_receipt` | `review-dispose` | `receipt` is not the task's current review. |
| `invalid_review_dispositions`, `invalid_review_disposition` | `review-dispose` | No entries, more than 32, an unknown or already dismissed finding, or a bad rationale. |
| `governance_not_configured`, `missing_frozen_configuration` | `complete`, `export` | The Blueprint in the snapshot names no verification profile. Capture a snapshot whose Blueprint sets `governance.checks`. |
| `binary_export_unsupported`, `sensitive_export_content`, `delivery_evidence_limit` | `export` | A changed file is binary, content matches a secret pattern, or the evidence is larger than 8 MiB. |

Three refusals do change the state, because a reasoning turn was already spent:
`review_draft_required`, `review_finding_path_missing` and `review_finding_line_missing`.

## What is not built

- **A model driving the loop.** The CLI accepts reasoning only as a one-step script inside a packet
  or a review input. The library has `Supervisor::reason` for any backend, and no command calls it
  with a live provider. Planned, not built: BRC-035.
- **Check kinds beyond build, tests, review and coverage.** A task that declares `sanitizer`,
  `benchmark` or another kind gets the guard `unsupported_check`. Benchmark adapters are planned,
  not built: BRC-045.
- **Analysis criteria.** An acceptance criterion with method `analysis` blocks verified completion.
  The backlog has no task for an analysis adapter.
- **Review of a large candidate.** The whole source goes into one review request of at most 16
  context items. The fixture in the guide uses 10. The backlog has no task that raises this limit.
- **Parallel work.** One supervisor dispatches one action at a time. Planned, not built: BRC-040
  and BRC-041.
- **Delivery beyond a local file.** Export does not commit, push or deploy. Planned, not built:
  BRC-051 and BRC-056.
- **Other platforms.** Process execution, signal handling and recovery are qualified for reviewed,
  cooperating processes on macOS only.

**Read next:** [the offline loop guide](../guides/run-the-offline-loop.md) ·
[actions-and-checks.md](actions-and-checks.md) · [authority-and-policy.md](authority-and-policy.md)
