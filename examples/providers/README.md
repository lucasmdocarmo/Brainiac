# Provider examples

**Who this is for:** someone who wants to see how the engine reads a model provider's reply, keeps
a budget and decides what may leave the machine, without calling a provider.

This folder holds a recorded provider reply in the engine's own format, the route and budget files
that go with it, an egress policy, and two templates for a live configuration. This page runs the
offline commands on them. Every command here works without a network, an account or a credential.

**Do not run `brainiac provider live` or `brainiac provider smoke` to try these files.** Those two
commands call a provider on the operator's account and cost money. Only the operator runs them,
with their own configuration. Nothing on this page needs them.

## Terms

| Term | Meaning |
|---|---|
| Provider | A company's model API: Anthropic or OpenAI. |
| Normalized events | A provider's reply rewritten as a list of events in one format (`brainiac-provider/v1`): `start`, `usage`, text or a tool call or a `refusal`, and `end`. Both providers are reduced to this. |
| Reasoning request | The question that was asked (`brainiac-reasoning-request/v1`). Its digest ties a reply to it. |
| Route | Which provider and model a request goes to, and which reply tools the model may use: `action`, `structured_reply`. |
| Role | Who the request is for: `planner`, `implementer` and so on. A budget lists the routes each role may use. |
| Budget | Limits for one run (`brainiac-provider-budget/v1`): requests, turns, time, output bytes, tokens. |
| Ledger | A directory with a database where the engine records each request before it is sent and its result after. The budget is counted from the ledger. |
| Egress policy | The statement of what may leave the machine (`brainiac-provider-egress/v1`): a mode (`offline`, `no_egress` or `live`), a size limit, and the exact endpoints with the credential file each one uses. |
| Replay | Feeding a recorded reply to the engine in place of a network call. |

## Why there is a boundary around providers

A provider's reply is the least trustworthy input the engine has, and a call to a provider is the
one place where data leaves the machine and money is spent. So three things are separate from the
call itself and are checked before it:

- **Normalization.** Whatever the provider sends is reduced to proposals, drafts and refusals. A
  tool call from a model is data. It runs nothing.
- **The budget.** A request is written to the ledger before it is sent. A run cannot exceed its
  limits by crashing and starting again, because the ledger remembers.
- **The egress policy.** Unless the policy's mode is `live` and it lists the endpoint, nothing is
  sent and no credential is read.

## The files

| File | What it is | Used by |
|---|---|---|
| `request.json` | A reasoning request for the task `task:design`. Its candidate and configuration are made-up digests. | `provider normalize`, `provider replay`, `provider wire-replay` (`--request`) |
| `events.json` | A normalized reply to that request: the model refuses. Usage is unknown (`null`). | `provider normalize`, `provider replay` (`--file`) |
| `route.json` | A route to the provider `offline-fixture`, model `contract-fixture`. These names stand for no real endpoint. | `provider normalize` (`--route`) |
| `budget.json` | A budget for the role `planner`: 3 requests, 3 turns, no fallback. | `provider replay`, `provider budget-status` (`--config`) |
| `egress-offline.json` | An egress policy in mode `offline` with no destination. | `provider egress-check` (`--file`) |
| `openai-route.json`, `anthropic-route.json` | Routes to the providers `openai` and `anthropic` with the fixture model `test-model`. | `provider wire-replay` (`--route`) |
| `http-options.json` | Limits for the HTTPS connectors: output tokens, wire bytes, wire events. | `provider wire-replay` (`--config`) |
| `openai-live.template.json`, `anthropic-live.template.json` | Templates for the operator's live configuration (`brainiac-provider-live/v1`). Their egress mode is `offline`, their paths and model id are placeholders. | the operator only: `provider live`, `provider smoke` |
| `wire/` | Eight streams in the providers' own format. | [wire](wire/README.md) |

## Try it

Run from the repository root.

**1. Normalize a recorded reply.**

```console
$ brainiac provider normalize --file examples/providers/events.json \
    --request examples/providers/request.json --route examples/providers/route.json
{
  "calls": [],
  "error": null,
  "outputBytes": 364,
  "reply": {
    "refusal": {
      "reason": "This fixture supplies no execution authority."
    }
  },
  "request": "4fe778dd97153582d872ec412cd90bd8f74e48c898c1f695222d3cd721e34114",
  "route": {
    "model": "contract-fixture",
    "provider": "offline-fixture",
    "tools": [
      "action",
      "structured_reply"
    ]
  },
  "schema": "brainiac-provider/v1",
  "termination": "refused",
  "usage": {
    "costMicrounits": null,
    "currency": null,
    "inputTokens": null,
    "outputTokens": null
  }
}
```

`request` is the digest of `request.json`: the reply is tied to the question. `termination` is
`refused` and `reply.refusal` carries the model's reason. `calls` is empty: nothing was proposed.
The four `null` values under `usage` mean "the provider did not say". The engine never fills in a
number it was not given.

**2. Check an egress policy.**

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

The policy is well formed, and the command says what it did not do: no credential was read
(`credentialsResolved`) and nothing was sent (`dispatched`).

**3. Replay against a budget.** The ledger is a directory you create, outside any target
repository and workspace. Keep it between calls: it is the memory of the budget.

```console
$ mkdir /tmp/demo/ledger
$ brainiac provider replay --root /tmp/demo/ledger --run run:provider-example \
    --config examples/providers/budget.json --file examples/providers/events.json \
    --request examples/providers/request.json --role planner
{
  "budget": {
    "config": "621517f39d614dda0325fec2cad7131b4cc922405cd38578f418e6ebc28f7992",
    "costStatus": "incomplete_or_delayed",
    "costUnavailableRequests": 1,
    "entries": [
    …
    "knownTokenSubtotal": 0,
    "observedCostsByCurrency": {},
    "requests": 1,
    "run": "run:provider-example",
    "schema": "brainiac-provider-budget-report/v1",
    "totalTokens": null,
    "transportConfiguration": null,
    "turns": 1,
    "usageUnavailableRequests": 1
  },
  "diagnostic": null,
  "reply": {
    "refusal": {
      "reason": "This fixture supplies no execution authority."
    }
  },
  "schema": "brainiac-provider-replay/v1",
  "success": true
}
```

One request is recorded. `costStatus` is `incomplete_or_delayed` because the reply carried no
usage, and the report says so instead of showing zero cost.

Run the same command twice more. Both succeed. The fourth time:

```console
$ brainiac provider replay --root /tmp/demo/ledger --run run:provider-example \
    --config examples/providers/budget.json --file examples/providers/events.json \
    --request examples/providers/request.json --role planner
{
  "budget": {
    "config": "621517f39d614dda0325fec2cad7131b4cc922405cd38578f418e6ebc28f7992",
    "costStatus": "incomplete_or_delayed",
    "costUnavailableRequests": 3,
    "entries": [
    …
    "knownTokenSubtotal": 0,
    "observedCostsByCurrency": {},
    "requests": 3,
    "run": "run:provider-example",
    "schema": "brainiac-provider-budget-report/v1",
    "totalTokens": null,
    "transportConfiguration": null,
    "turns": 3,
    "usageUnavailableRequests": 3
  },
  "diagnostic": "provider_budget_exhausted",
  "reply": null,
  "schema": "brainiac-provider-replay/v1",
  "success": false
}
$ echo $?
3
```

The budget allows three requests. The fourth was not attempted: `requests` is still 3. Exit code 3
means the command worked and the result is not a success.

`brainiac provider budget-status --root /tmp/demo/ledger --run run:provider-example --config
examples/providers/budget.json` prints the budget report by itself at any time.

## What can go wrong

**The budget file changed after the run began.** A ledger is bound to the budget it started with.
Here `maxRequests` was raised from 3 to 5 in a copy:

```console
$ brainiac provider replay --root /tmp/demo/ledger --run run:provider-example \
    --config /tmp/demo/host/budget-changed.json --file examples/providers/events.json \
    --request examples/providers/request.json --role planner
{
  "error": "provider_budget_binding_mismatch",
  "schema": "brainiac-diagnostic/v1"
}
```

A run cannot give itself more budget. A different budget needs a new run and a new ledger.

| Code | Exit | Cause | What to do |
|---|---|---|---|
| `provider_budget_binding_mismatch` | 2 | The `--config` file is not the one this ledger was started with. | Use the original file, or start a new run with a new ledger. |
| `provider_budget_exhausted` (in `diagnostic`) | 3 | The run has used its requests or turns. | Stop, or start a new run with a budget the operator chose. |
| `invalid_provider_role` (in `diagnostic`) | 3 | `--role` names a role the budget's `roles` does not list. | Use a role the budget lists. |
| `provider_interrupted_request_unresolved` | 2 | An earlier request was recorded and never finished, for example because the process was killed. Its reservation stays charged. | Resolve that request first; see [providers](../../docs/engine/providers.md). |
| `provider_egress_denied` | 2 | A live call was attempted under a policy that does not allow it. | The operator changes the policy, if the call is wanted. |
| `"termination": "failed"` | 3 | The reply ended with an error, such as a rate limit. | Read `error`; see the [wire examples](wire/README.md). |

## What is not built, and what was not run

- The two HTTPS connectors are implemented and tested offline. Their acceptance test against real
  accounts has not been run (BRC-030 and BRC-031 are implemented, not verified).
- A workflow driven by a provider is planned, not built (BRC-035). `provider live` makes one
  generation call and prints the normalized reply; it performs no action.
- The outputs on this page come from the offline commands only. The live templates were read, not
  used.

**Read next:** [wire examples](wire/README.md) for replies in the providers' own format, and
[providers](../../docs/engine/providers.md) for routes, budgets, the egress policy and the live
configuration in full.
