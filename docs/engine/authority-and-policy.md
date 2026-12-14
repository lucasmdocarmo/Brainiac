# Authority and policy

**Who this is for:** An engineer who operates the Brainiac engine or changes its code and needs to
know who is allowed to do what, and where that is enforced.

This document explains the engine's permission model: the actors, the grant an operator issues, how
the policy evaluator decides on one action, what an approval is, which refusals exist and what the
engine does not defend against. After reading it you can write a grant file, test a request with
`brainiac policy check`, read a refusal code and say which layer produced it.

## The problem

The engine lets a model propose changes to a repository and commands to run in it. Model output is
text from an untrusted source. So are the repository's own files, a skill's instructions and a build
tool's output. If any of those could decide what the engine does, a sentence in a README could
delete files or send source code to a server.

The engine separates two things. A *proposal* says what someone would like to happen. A *grant* says
what the operator allows. Only the operator writes grants. The engine acts when a proposal fits
inside a grant, and it writes down the decision either way.

## Terms

| Term | Meaning |
|---|---|
| Operator | The person who runs `brainiac` and decides what a run may do. |
| Host | The trusted program or shell that calls the engine for the operator: it supplies grants and other operator-owned files. |
| Engine | The `brainiac` program and its library `brainiac_core`. |
| Reasoning backend | The source of proposals: the offline `scripted` backend or a model provider. |
| Skill | A package of instructions given to the reasoning backend as context. |
| Effect | A class of consequence an action can have, for example `read_source` or `patch_source`. |
| Area | A class of thing an action touches, for example `source_patch` (files it may replace). |
| Resource | One area plus one name: `{"area": "source_patch", "name": "src/lib.rs"}`. |
| Scope | A set of limits: allowed effects, allowed resources, a maximum timeout, whether an approval is needed, and declared isolation. |
| Resolved action | A proposal plus everything needed to execute exactly it: configuration, tool and artifact digests, resources and timeout. |
| Digest | A SHA-256 hash written as 64 lowercase hexadecimal characters. It names exact bytes. |
| Action digest | The digest of a resolved action's canonical JSON (object keys sorted). |
| Grant | An operator-owned JSON file that allows one resolved action, named by its action digest, under four scopes. |
| Policy evaluator | The function `policy::evaluate` in `src/policy.rs`. It takes a resolved action and a context and returns a decision. It reads no files and has no side effects. |
| Decision | The evaluator's answer, schema `brainiac-policy-decision/v1`: `allowed`, a `reason` code, a `binding` and the action digest. |
| Binding | The digest of the action together with the whole context it was judged in. |
| Approval | An operator's yes to one pending decision, tied to that decision's binding. |
| Candidate digest | The digest of the file list of a workspace's `source` directory. Printed by `brainiac candidate inspect`. |
| Configuration digest | The digest that names the frozen configuration of a snapshot. See [Snapshots, workspaces and evidence](snapshots-workspaces-evidence.md). |
| Journal | The engine's durable record of action attempts. See the same document. |

## Who may do what

| Actor | May | May not |
|---|---|---|
| Operator (through the host) | Choose the project, the configuration bundle and the state directories. Write grants, review grants and egress configuration. | Nothing is forbidden to the operator: the engine trusts the operator's files. |
| Engine | Evaluate each action against the grant, execute an allowed action, record the decision and the result. | Widen a grant, act without one, or count a model's statement as proof. |
| Reasoning backend | Return proposals: a patch, a command, a plan draft, review findings. | Execute anything, supply a grant or an approval, or receive credentials. |
| Skill | Add instructions and reference text to a reasoning request. | Grant anything. A skill's `requestedTools` list is a request, not a permission. |
| Project files (including the Blueprint) | Declare what the project needs. `brainiac blueprint check` validates the declaration. | Enlarge a grant. See the note on the Blueprint below. |
| Project tools (compiler, test runner) | Run as child processes with a cleared environment inside the limits the executor sets. | Write outside the build and scratch directories they were given. |

A note on the Blueprint. A Blueprint (the project's JSON manifest) has a `policy` section with
fields such as `requestedEffects` and `sourcePatchPaths`. `blueprint check` validates that section
and the snapshot freezes it. The policy evaluator does not read it. The `project` scope the
evaluator uses comes from the grant file. An operator who wants the Blueprint's limits enforced
copies them into the grant's `project` scope.

## Effects, areas and operations

An action names one operation. The engine derives the required effects from the operation, so a
proposal cannot drop a requirement by leaving it out.

| Operation (wire name) | Required effects | Meaning |
|---|---|---|
| `inspect/v1` | `read_source` | Read named source paths. |
| `record-design/v1` | `export_evidence` | Store a design note as evidence. |
| `patch/v1` | `read_source`, `patch_source` | Replace whole files in the workspace. |
| `command/v1` | `read_source`, `execute_process` | Run one reviewed command. |
| `check/v1` | `read_source`, `execute_process` | Run the project's build or tests. Only the pairs `cargo` + `project-declared-cargo` and `cmake-ctest` + `project-declared-cmake` are accepted. |

Each resource area belongs to one effect. An action must declare a resource for every effect it
uses, and may only name areas whose effect it declares.

| Area | Effect | How a scope covers it |
|---|---|---|
| `source_read` | `read_source` | Subtree: the scope's name, or anything below `name/`. |
| `source_patch` | `patch_source` | Subtree. |
| `build_write`, `scratch_write` | `execute_process` | Subtree. |
| `evidence` | `export_evidence` | Subtree. |
| `toolchain_read` | `execute_process` | Exact name only. |
| `network` | `network` | Exact name only. |
| `credential` | `use_credential` | Exact name only. |
| `remote` | `write_remote` | Exact name only. |
| `environment` | `deploy` | Exact name only. |

The effect vocabulary has nine names: `read_source`, `patch_source`, `execute_process`,
`export_evidence`, `network`, `use_credential`, `write_remote`, `delegate` and `deploy`. No
operation requires the last five, and `delegate` has no area. An action that declares one of them is
refused with `unsupported_action_effect`. Planned, not built: remote writes (BRC-051), deployment (BRC-056) and
delegation to another coding agent (BRC-058).

A subtree name is a safe local name: at most 4096 bytes, parts separated by `/`, no empty part, no
`.` or `..`, no `.git` in any letter case, no backslash, colon, NUL or control character. An
absolute path is not a safe local name. `src` covers `src/main.rs` and does not cover
`src-other/main.rs`.

## The scope

A scope is the unit of limits. The evaluator takes four of them: `host`, `project`, `run` and
`backend`. An action must fit inside all four, so the effective permission is their intersection.

| Field | Type | Meaning |
|---|---|---|
| `effects` | list of effect names | Effects this scope allows. |
| `resources` | list of resources | What this scope covers, by the rules in the table above. |
| `max_timeout_ms` | integer | The longest `timeout_ms` an action may ask for. |
| `approval_required` | boolean | When true in any scope, the action also needs an approval. |
| `isolation` | list of `filesystem`, `network`, `process_tree` | Isolation the scope declares. An action with `execute_process` needs all three in every scope. |

The four scopes let different owners narrow the same run: the operator's upper bound (`host`), the
limits for this project (`project`), the limits for this run (`run`) and what the reasoning backend
and executor support (`backend`). All four are written by the operator in one file.

## The grant

A grant is a JSON file. The commands that change something take it as `--grant FILE`:
`patch apply`, `command run`, `check run` and `workflow step`.

| Field | Meaning |
|---|---|
| `grant` | An id with the prefix `grant:`, for example `grant:demo`. |
| `revision` | A number the operator raises when the grant changes. It is part of the binding. |
| `expires_at_ms` | Unix time in milliseconds. At or after it, the grant is inactive. |
| `revoked` | `true` makes the grant inactive. |
| `host`, `project`, `run`, `backend` | The four scopes. |
| `snapshot` | The candidate digest the action must be based on. |
| `configuration` | The configuration digest of the run's snapshot. |
| `run_id` | The run, with the prefix `run:`. |
| `action_digest` | The digest of the one resolved action this grant allows. |
| `redactions` | Literal strings to withhold from command output. |
| `reviewed_command` | `true` states that the operator reviewed the exact command. Required for `command run`, `check run` and a `workflow step` that runs a command or a check. |

What a grant binds:

- **One action.** The engine hashes the request file and compares it with `action_digest`. A
  different patch, tool, timeout or resource list gives a different digest.
- **One state of the source.** `snapshot` must equal the candidate digest at the moment of the
  action. After a patch is applied the candidate digest changes, so the same grant cannot be used
  again.
- **One configuration and one run.** `configuration` and `run_id` must match the action and the
  workspace.
- **A lifetime.** `expires_at_ms` and `revoked` are checked against the host clock twice: when the
  attempt is recorded and again immediately before it runs.

The grant file must live outside the workspace root, the project and the journal directory. Those
are places a model's patch or a build tool can write to. The engine resolves the grant's path to its
real location before it checks, so a link from an allowed directory into the workspace does not
pass. The file is limited to 65,536 bytes and 32 levels of nesting, and is rejected if it has an
unknown field.

## How one request is evaluated

The evaluator checks in this order and returns the first failure as the decision's `reason`.

1. `host_grant_inactive`: the grant is revoked or expired.
2. `stale_action`: the action's snapshot, configuration or run differs from the context's.
3. `unsupported_operation`: the operation is not one of the five, an `inspect/v1` path list is empty
   or unsafe, or a `check/v1` adapter and profile pair is unknown.
4. `unsupported_action_effect`: the action declares an effect its operation does not need.
5. `underdeclared_effects`: the action omits an effect its operation needs.
6. `missing_resource_or_budget`: `timeout_ms` is 0 or the resource list is empty.
7. `invalid_resource`: a resource name is empty, too long or not a safe local name, or its area
   belongs to an undeclared effect.
8. `unbound_effect`: a declared effect has no resource.
9. `unbound_inspect_path`: an `inspect/v1` path is not also a `source_read` resource.
10. `design_artifact_mismatch`, `patch_artifact_mismatch`: the operation's digest differs from the
    action's `artifact`.
11. For each scope in the order host, project, run, backend: `isolation_unavailable` if the action
    executes a process and the scope does not declare all three isolations; `outside_authority` if
    the timeout is over the scope's maximum, an effect is not in the scope, or a resource is not
    covered.
12. `approval_required`, `approval_expired`, `approval_binding_mismatch`: see Approvals.
13. `allowed`.

The same function runs in three places: in `brainiac policy check` (a simulation), when the journal
records an attempt (`prepare`) and again when the attempt is about to run (`start`). The last two
store the decision as evidence in the journal's artifact store. A refused attempt is kept with state
`rejected`.

## Worked example 1: simulate a decision

`brainiac policy check` evaluates a request file against a context file and prints the decision. It
changes nothing and allows nothing: its output says `"mode": "diagnostic-only"`. The context file
has the grant's fields without `action_digest`, `redactions` and `reviewed_command`, plus `now_ms`,
the time to evaluate at. The fixtures use made-up digests (`aaaa…`, `bbbb…`).

```console
$ brainiac policy check --request examples/control/request.json \
    --context examples/control/context.json
{
  "decision": {
    "action_digest": "170f229f7e2c81027e685c77129f0e0b57b69dfca1bdbee7157669d078a949b6",
    "allowed": true,
    "binding": "b3dd28b6010b87fc495b9b35ff0014ff591ffb5692d8eae8e159ece5e70012dd",
    "evaluated_at_ms": 1,
    "reason": "allowed",
    "schema": "brainiac-policy-decision/v1"
  },
  "evidence": null,
  "mode": "diagnostic-only"
}
```

The request asks to read `src/main.rs`; every scope covers `src`. Add `--store DIR` to keep the
decision as a `policy_decision` evidence record in an existing directory; `evidence` then holds its
id. The command is also the way to learn an action digest before writing a grant.

A refused decision is still a successful command: the exit code is 0 and the refusal is in
`reason`. Exit code 2 means the command could not evaluate at all, for example because a file is
missing (`input_unreadable`) or malformed (`invalid_document`).

## Worked example 2: a grant in use

This example uses a workspace made as described in
[Snapshots, workspaces and evidence](snapshots-workspaces-evidence.md): a project with `Cargo.toml`
and `src/lib.rs`, a workspace root `/tmp/demo/work` with run `auth-1`, an empty journal directory
`/tmp/demo/journal`, and operator files in `/tmp/demo/host`. The operator files are:

- `patch.json`: a `brainiac-patch/v1` document that replaces `src/lib.rs`
  (see [Actions and checks](actions-and-checks.md)). `brainiac patch preview` printed its digest,
  `9911a25f…`.
- `request.json`: the resolved action.
- `grant.json`: the grant.

```json
{
  "proposal": {
    "id": "action:edit-1",
    "task": "task:demo",
    "run": "run:auth-1",
    "snapshot": "fdb253c4d2468356a80f7cc883b602ddbe85d3c1a566a32348802ffd327b8bdc",
    "operation": {
      "patch/v1": { "diff": "9911a25f32ad257eaa01dabad1e3415f7780b28073d81613208f306aba9d1305" }
    },
    "effects": ["read_source", "patch_source"]
  },
  "configuration": "e8ad8bfef55ce72dd5e1d7e54769bbad1f1df2677f38be8fcee743ba7d825702",
  "tool": "116892114efc856e0a307ea6df10a84a88718ce717a7193641662056e3b3a255",
  "artifact": "9911a25f32ad257eaa01dabad1e3415f7780b28073d81613208f306aba9d1305",
  "environment": "local",
  "resources": [
    { "area": "source_read", "name": "src/lib.rs" },
    { "area": "source_patch", "name": "src/lib.rs" }
  ],
  "timeout_ms": 1000
}
```

`snapshot` is the candidate digest and `tool` is the `patchTool` value; `brainiac candidate inspect`
prints both. A context file with the scopes below and this request gave
`"action_digest": "82b8e356…"` from `policy check`. The grant repeats the same scope four times:

```json
{
  "grant": "grant:demo",
  "revision": 1,
  "expires_at_ms": 4102444800000,
  "revoked": false,
  "host": {
    "effects": ["read_source", "patch_source"],
    "resources": [
      { "area": "source_read", "name": "src" },
      { "area": "source_patch", "name": "src" }
    ],
    "max_timeout_ms": 1000,
    "approval_required": false,
    "isolation": []
  },
  "project": { "…": "the same five fields and values as host" },
  "run": { "…": "the same five fields and values as host" },
  "backend": { "…": "the same five fields and values as host" },
  "snapshot": "fdb253c4d2468356a80f7cc883b602ddbe85d3c1a566a32348802ffd327b8bdc",
  "configuration": "e8ad8bfef55ce72dd5e1d7e54769bbad1f1df2677f38be8fcee743ba7d825702",
  "run_id": "run:auth-1",
  "action_digest": "82b8e35697c3e42f1b36525f824c4874a19186f550c08eddf28bac2c1a6f931f",
  "redactions": [],
  "reviewed_command": false
}
```

The `project`, `run` and `backend` lines are shortened here. In the real file each one is a full
scope object.

**A grant placed where a model could write it is refused.** A copy of the grant inside the workspace
root:

```console
$ brainiac patch apply --root /tmp/demo/work --run auth-1 --journal /tmp/demo/journal \
    --file /tmp/demo/host/patch.json --request /tmp/demo/host/request.json \
    --grant /tmp/demo/work/grant.json --attempt attempt:edit-1
{
  "error": "untrusted_grant_location",
  "schema": "brainiac-diagnostic/v1"
}
```

**A grant for a different action is refused.** The same grant with another `action_digest`:

```console
$ brainiac patch apply --root /tmp/demo/work --run auth-1 --journal /tmp/demo/journal \
    --file /tmp/demo/host/patch.json --request /tmp/demo/host/request.json \
    --grant /tmp/demo/host/grant-other-action.json --attempt attempt:edit-1
{
  "error": "operator_action_mismatch",
  "schema": "brainiac-diagnostic/v1"
}
```

**A grant that is too narrow is refused, and the refusal is recorded.** Here the `run` scope covers
`source_patch` only under `docs`, and the request (id `action:edit-0`) wants `src/lib.rs`:

```console
$ brainiac patch apply --root /tmp/demo/work --run auth-1 --journal /tmp/demo/journal \
    --file /tmp/demo/host/patch.json --request /tmp/demo/host/request-0.json \
    --grant /tmp/demo/host/grant-narrow.json --attempt attempt:edit-0
{
  "error": "outside_authority",
  "schema": "brainiac-diagnostic/v1"
}
```

All three exit with code 2 and leave `src/lib.rs` in the workspace unchanged.

**The matching grant is accepted:**

```console
$ brainiac patch apply --root /tmp/demo/work --run auth-1 --journal /tmp/demo/journal \
    --file /tmp/demo/host/patch.json --request /tmp/demo/host/request.json \
    --grant /tmp/demo/host/grant.json --attempt attempt:edit-1
{
  "after": "ce4089234be190929fae69680a0de140f17e17d630188935ce29372fb30cecd4",
  "before": "fdb253c4d2468356a80f7cc883b602ddbe85d3c1a566a32348802ffd327b8bdc",
  "evidence": "f46d2e170d59a921dc1223018536a0d7d46d7628728da0607f9033f652a8cde5",
  "intent": "f6d4ac76f5fdafe2a56607f9663c5291548894971e06c7d8d4b7328ff1312ee5",
  "schema": "brainiac-patch-result/v1"
}
```

The file in `/tmp/demo/work/auth-1/source/src/lib.rs` now has the new content. The file in the
project is untouched. Running the same command again fails with `stale_candidate`: the candidate
digest is now `ce408923…`, not the `fdb253c4…` the patch and the grant name.

The journal kept both attempts, the refused one included:

```console
$ brainiac journal recover --root /tmp/demo/journal
{
  "attempts": [
    {
      "action": "action:edit-0",
      "evidence": "4d22525787e905fca2caa5eb9472b7b5836db45eab6fde6bdffefb2e7ebdea59",
      "external_identity": null,
      "generation": 1,
      "id": "attempt:edit-0",
      "run": "run:auth-1",
      "state": "rejected"
    },
    …
  ],
  "generation": 4,
  "schema": "brainiac-journal/v1"
}
```

The second attempt, `attempt:edit-1`, has state `succeeded`; the full output is in the journal
section of [Snapshots, workspaces and evidence](snapshots-workspaces-evidence.md). The `evidence`
of the rejected attempt is a `policy_decision` record in
`/tmp/demo/journal/artifacts`. Its payload is the decision:

```json
{"schema":"brainiac-policy-decision/v1","allowed":false,"reason":"outside_authority","binding":"795e78c880f94b5eecdffe4bd7075d88763c9c3c159c19a913aafdc3ff48968e","action_digest":"6cfb1c61ada9cc0fbe8c3885eb260d1e8bfdaa5fd71283d233e3c44a775049a3","evaluated_at_ms":1797249859404}
```

A journal holds one attempt per run and action id. Offering `action:edit-0` again with a different
attempt id or different content fails with `action_identity_conflict`. To try again, the proposal
gets a new action id.

## Approvals

A scope with `"approval_required": true` means: fitting inside the scopes is not enough, the
operator must also say yes to this exact action. The evaluator first returns `approval_required`
with a `binding`. An approval is issued for that binding and has an expiry time. A later evaluation
with the approval is allowed only if the binding is still the same. The binding covers the action,
the grant's id, revision, expiry and revocation flag, all four scopes, the snapshot, the
configuration and the run. Change any of them and the approval fails with
`approval_binding_mismatch`. After its expiry it fails with `approval_expired`.

The `Approval` type cannot be read from JSON. It can only be built in code, by
`policy::Approval::issue`, from a decision whose reason is `approval_required`. A file that looks
like an approval therefore gives nothing.

Not built: no CLI command accepts an approval. Every CLI path evaluates with no approval, so a
grant with `approval_required: true` in any scope always ends in `approval_required`:

```console
$ brainiac policy check --request /tmp/demo/host/request.json \
    --context /tmp/demo/host/context-approval.json
{
  "decision": {
    "action_digest": "82b8e35697c3e42f1b36525f824c4874a19186f550c08eddf28bac2c1a6f931f",
    "allowed": false,
    "binding": "1dffdbd10652adafbfe85522525f26e2027c826c2f70b1d73d0890c45ce7ca42",
    "evaluated_at_ms": 1797000000000,
    "reason": "approval_required",
    "schema": "brainiac-policy-decision/v1"
  },
  "evidence": null,
  "mode": "diagnostic-only"
}
```

Approvals are usable only by a program that links `brainiac_core`. The backlog has no task for a
CLI approval input; deployment approvals belong to BRC-056 (planned).

## Other operator-owned inputs

The action grant is not the only file the engine accepts only from the operator. Each of these is
rejected when its path is inside the workspace root or the project; the workflow commands also
reject a path inside the journal.

| Input | Command | Binds | Refusal when misplaced | Described in |
|---|---|---|---|---|
| Review grant: `issuer`, `reviewer_session`, `implementer_session`, `request`, `expires_ms`, optional `disposition` | `workflow review`, `workflow review-dispose` | One review request digest. Reviewer and implementer sessions must differ (`review_independence_required`). | `untrusted_workflow_input` | [Supervision and completion](supervision-and-completion.md) |
| Context grant: `request`, `sources`, `artifacts`, `expiresMs` | `context select` | One context request digest and the source paths and artifacts a model may be shown. | `untrusted_context_input` | [Providers](providers.md) |
| Decision files for `workflow retry`, `repair`, `cancel` | those commands | A workflow sequence number. | `untrusted_workflow_input` | [Supervision and completion](supervision-and-completion.md) |
| Planning and verification inputs | `spec`, `plan`, `verify evaluate`, `skill select` | The operator's request. | `untrusted_feature_input`, `untrusted_governance_request` | [Planning](planning.md) |

## Provider egress

Egress means data leaving the machine for a model provider. It is governed by a separate
operator-owned document, schema `brainiac-provider-egress/v1`
([JSON schema](../../schemas/provider-egress-v1.json)), not by the action grant.

| Field | Rule |
|---|---|
| `mode` | `offline`, `no_egress` or `live`. Only `live` lets a connector send. There is no default. |
| `maxRequestBytes` | 1 to 65,536. The largest serialized reasoning request. |
| `destinations` | At most 16. Each has a `provider` name, one exact `endpoint` and a `credential` file name. One destination per provider. |

An endpoint is `https://`, a lowercase DNS name, the default port and literal path parts of letters,
digits, `_` and `-`. No user name, port, IP address, query, fragment or percent escape. A
`credential` is a file name in the operator's private vault, never the secret itself. With mode
`offline` or `no_egress` a send is refused with `provider_egress_denied` before any credential is
read. A provider with no destination is refused with `provider_destination_denied`.

`brainiac provider egress-check` validates such a file. It reads no credential and sends nothing:

```console
$ brainiac provider egress-check --file examples/providers/egress-offline.json
{
  "credentialsResolved": false,
  "destinations": 0,
  "dispatched": false,
  "maxRequestBytes": 65536,
  "mode": "offline",
  "schema": "brainiac-provider-egress/v1",
  "valid": true
}
```

Credentials, the vault and the live commands are covered in [Providers](providers.md).

## Where each rule is enforced

| Rule | Enforced in |
|---|---|
| Effect names form a closed list | `src/authority.rs` (`Effect`, and the library-only first check `HostGrant::check_effect_names`) |
| Scopes, resources, timeout, isolation declaration, approval | `src/policy.rs` (`evaluate`) |
| Grant location, `action_digest`, `reviewed_command` | `src/local_commands.rs` (`execute_local`, `workflow_local`) |
| Decision recorded before an effect; second evaluation before running | `src/journal.rs` (`prepare`, `start`) |
| Operator files read without following a final link, with size limits | `src/bounded_fs.rs` |
| One process at a time owns a workspace or a journal | `src/ownership.rs` (exclusive `flock`), used by `src/workspace.rs` and `src/journal.rs` |
| Run configuration read only from the verified snapshot archive | `src/governance.rs` (`Frozen::load`) |
| Cancellation and deadline for a reasoning call | `src/control.rs` (`reasoning_cancelled`, `reasoning_deadline`) |
| Tests | `tests/foundation.rs`, `tests/m1_control.rs`, `tests/m2_governance.rs` |

## Refusals

A refused command prints `{"schema": "brainiac-diagnostic/v1", "error": "<code>"}` on standard
error and exits with code 2. `policy check` reports an evaluator code as `decision.reason` and
exits 0.

| Code | Cause | What to do |
|---|---|---|
| `invalid_arguments` | A flag is missing, repeated or unknown. | Compare with `brainiac --help`. |
| `input_unreadable`, `input_limit`, `invalid_document` | A JSON input is missing, is a link, exceeds 65,536 bytes or 32 levels, or has a wrong or unknown field. | Fix the file. |
| `invalid_operator_grant` | The grant path does not exist. | Give the right path. |
| `untrusted_grant_location` (`untrusted_workflow_input` from `workflow step`) | The grant is inside the workspace root, the project or the journal. | Keep operator files in a separate directory. |
| `operator_action_mismatch` | The request's digest is not the grant's `action_digest`. | Get the digest from `policy check` and issue a grant for this request. |
| `command_review_required` | A command or check ran with `reviewed_command: false`. | Review the command, then set it to `true`. |
| `host_grant_inactive` | The grant is revoked or expired. | Issue a new grant. |
| `stale_action` | Snapshot, configuration or run of the action and the grant differ. | Rebuild the request from current `candidate inspect` values. |
| `unsupported_operation`, `unsupported_action_effect`, `underdeclared_effects` | The operation or its effect list is not one the engine accepts. | Use the effects in the operations table. |
| `missing_resource_or_budget`, `invalid_resource`, `unbound_effect`, `unbound_inspect_path` | The resource list or timeout is malformed. | List one safe resource per effect and a timeout above 0. |
| `patch_artifact_mismatch`, `design_artifact_mismatch` | `artifact` differs from the operation's digest. | Use the digest printed by `patch preview`. |
| `isolation_unavailable` | A scope does not declare all three isolations for a process action. | Declare them only if the host provides them. |
| `outside_authority` | A scope does not allow the effect, the resource or the timeout. | Narrow the request or issue a wider grant. |
| `approval_required`, `approval_expired`, `approval_binding_mismatch` | An approval is needed, too old or for a different state. | From the CLI: use a grant without `approval_required`. |
| `action_identity_conflict` | The journal already has this run and action id with other content or another attempt id. | Give the new proposal a new action id. |
| `stale_candidate` | The workspace source is not the state the patch or command names. | Rebuild the request on the current candidate digest. |
| `workspace_busy`, `journal_busy` | Another process owns the workspace or the journal. | Wait for it to end. |

## What the engine does not protect against

- **The grant is not authenticated.** The engine cannot tell who wrote a grant file. It checks where
  the file is and what it binds. Anyone who can write a file outside the three excluded directories
  and run `brainiac` as the operator's user can grant anything.
- **The same user is trusted.** Ownership locks are advisory `flock` locks. They stop a second
  engine process, not a program that ignores them. State files are protected by file permissions
  only.
- **`policy check` is not a gate.** Its `allowed` is an answer to a question, not a permission.
- **The Blueprint's `policy` section is not applied at admission.** Only the grant's scopes are.
- **Declared isolation is a declaration.** The evaluator checks that scopes list `filesystem`,
  `network` and `process_tree`. It does not test the host. The executor's sandbox is built for
  reviewed build tools that cooperate, on macOS only; on other systems a command is refused with
  `unsupported_command_host`. It is not a container for hostile code.
- **Secret detection is a short fixed list**: private-key headers and the token prefixes `AKIA`,
  `ASIA`, `ghp_`, `github_pat_`, `sk-ant-` and `sk-proj-`, plus the literal strings in `redactions`.
  An unknown or encoded secret passes.
- **The egress list is not a firewall.** It limits where the engine's own connector sends. Build
  and test processes are kept off the network by the executor's sandbox, a separate mechanism with
  the limits in the previous point.
- **Expiry uses the host clock.** A wrong clock changes when a grant ends.
- **Hostile inputs have not been tested as a suite.** Planned, not built: the recovery, isolation
  and authority adversarial suite (BRC-064).

**Read next:** [Snapshots, workspaces and evidence](snapshots-workspaces-evidence.md) · [Actions and checks](actions-and-checks.md) · [Providers](providers.md)
