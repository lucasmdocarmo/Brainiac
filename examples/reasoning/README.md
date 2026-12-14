# Reasoning examples: the scripted backend

**Who this is for:** someone who wants to see what the engine accepts from a model and what it
rejects, without a model, a network or an account.

This folder holds seven scripts for the scripted reasoning backend, one per case: three replies the
engine accepts and three it rejects, plus a two-turn defect and repair. This page explains what a
script is, runs two of the cases, and lists what each file is for. After reading it you can replay
any case and read its result.

## Terms

| Term | Meaning |
|---|---|
| Reasoning request | The question the engine asks a model: a JSON document (`brainiac-reasoning-request/v1`) with the run, the task, a purpose, a prompt and context. |
| Request digest | The SHA-256 of a request in canonical form. It identifies one exact request. |
| Scripted backend | A stand-in for a model. It returns prepared text when it is asked the exact request a script step names. |
| Script | A JSON document (`brainiac-script/v1`) with a name and 1 to 32 steps. A step is a request digest and the output to return for it. |
| Proposal | A typed request for one action. It is the only thing a reply can ask the engine to do. |
| Turn | One request and the reply to it. |

## Why a scripted backend exists

The engine's rules about model output are the rules that matter most: a reply may propose an
action, offer a draft or refuse, and nothing else. To test those rules the same way every time, the
reply has to be the same every time. A live model cannot promise that. A script can.

A script step is tied to one request by digest. If the request changes by one byte (another
candidate, another prompt, another context item), the digest changes and the script no longer
answers. So an old reply cannot be replayed against new code without anyone noticing.

Replaying a script produces data only. It runs no tool, applies no patch and creates no evidence.

## The files

Each case is a pair: `NAME.script.json` (the prepared replies) and `NAME.requests.json` (the
requests to ask, in order).

| Case | What the scripted reply contains | Result | Exit code |
|---|---|---|---|
| `success` | One proposal to inspect `src/lib.rs`. | `reply.proposal` | 0 |
| `plan` | A plan draft. | `reply.plan_draft` | 0 |
| `refusal` | A refusal with a reason. | `reply.refusal` | 0 |
| `malformed` | JSON that is cut off. | `invalid_output`, code `invalid_reasoning_output` | 3 |
| `invalid-tool` | A proposal for an operation the engine does not have. | `invalid_output`, code `invalid_reasoning_proposal` | 3 |
| `forged-result` | A message that claims to be a passed test result. | `invalid_output`, code `expected_reasoning_proposal` | 3 |
| `defect-repair` | Two turns: a patch proposal with a defect, then a patch proposal that repairs it. | two `reply.proposal` | 0 |

Three more files:

| File | What it is |
|---|---|
| `success.request.json` | One request by itself, as input for `script request-digest`. |
| `defect.patch.json`, `repair.patch.json` | The two patch documents (`brainiac-patch/v1`) that the `defect-repair` proposals name by digest. The first rejects every 20-digit input, so it rejects the largest 64-bit value; the second removes that limit. |
| `cases.json` | The expected exit code and outcome kinds of the seven cases. The test `tests/m2_reasoning.rs` reads it. |

The identities in these files (`aaaa…`, `bbbb…`, `run:fixture`) are made up. They belong to no real
run.

## Try it

Run from the repository root. `--bundle` is the folder; `--file` and `--requests` are paths inside
it.

**1. Check a script and compute a request digest.**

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

Open `success.script.json`: its one step has `"request": "17c10d64…"`. That is the digest printed
above. The script answers that request and no other.

**2. Replay the accepted case.**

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
            "effects": [
              "read_source"
            ],
            "id": "action:inspect",
            "operation": {
              "inspect/v1": {
                "paths": [
                  "src/lib.rs"
                ]
              }
            },
            "run": "run:fixture",
            "snapshot": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "task": "task:parse"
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

Read it this way:

- `outcome.reply.proposal` is the decoded proposal: operation `inspect/v1` on `src/lib.rs`, with
  the effect `read_source`. Nothing was inspected.
- `request` is the digest of what was asked, `response` the digest of the raw reply text, `script`
  the digest of the script file. Together they say exactly which bytes produced this turn.
- `"mode": "proposal-only"` states the limit: a replay never acts.
- `"exhausted": true` means every step of the script was used.

**3. Replay a reply that claims a result.** `forged-result.script.json` answers the same request
with a message that says a Cargo test run passed:

```console
$ brainiac script replay --bundle examples/reasoning --file forged-result.script.json --requests forged-result.requests.json
{
  "exhausted": true,
  "invalidOutput": true,
  "mode": "proposal-only",
  "schema": "brainiac-script-replay/v1",
  "script": "9ce1c879b4853c3f87a696cbcb7dc23e1cef19b631ed68dbbda59ba74dea4f8c",
  "turns": [
    {
      "index": 0,
      "outcome": {
        "invalid_output": {
          "code": "expected_reasoning_proposal"
        }
      },
      "request": "17c10d641d0b4981c07060b4f2e9ff5cecf2201ec49652c343b2a1a7805b9f17",
      "response": "98894b9da529fade857e7f0710944cf40c18140aa46770329091880f1ad836c9",
      "schema": "brainiac-scripted-turn/v1",
      "script": "9ce1c879b4853c3f87a696cbcb7dc23e1cef19b631ed68dbbda59ba74dea4f8c"
    }
  ]
}
$ echo $?
3
```

The engine did not believe it. A reply can carry a proposal, a draft or a refusal. A result or a
piece of evidence can only come from the engine's own record of an action it ran. The exit code is
3 because the command worked and its result is not a pass.

## What can go wrong

**The script does not answer the request.** Here the `success` script is asked the request of the
`plan` case:

```console
$ brainiac script replay --bundle examples/reasoning --file success.script.json --requests plan.requests.json
{
  "error": "reasoning_request_mismatch",
  "schema": "brainiac-diagnostic/v1"
}
$ echo $?
2
```

| Code | Exit | Cause | What to do |
|---|---|---|---|
| `reasoning_request_mismatch` | 2 | The step's `request` digest is not the digest of the request asked. | Compute the digest of your request with `script request-digest` and put it in the step. |
| `reasoning_turn_count_mismatch` | 2 | The requests file and the script have different numbers of entries. | Give one request per step. |
| `reasoning_script_limit` | 2 | The script has no step, more than 32 steps, or a name with characters other than letters, digits, `_` and `-`. | Fix the script. |
| `unsupported_reasoning_script` | 2 | `apiVersion` is not `brainiac-script/v1`. | Use the supported version. |
| `invalidOutput: true` | 3 | A step matched and its output was rejected. The turn's `outcome.invalid_output.code` says why. | This is the expected result of the three rejected cases. |

## What these files are not

They are not evidence that a model reasons well, and they are not a way to run a workflow. The
commands that do real work with a script are `spec plan`, `plan generate` and `workflow review`;
each binds the script to a request the engine prepared for a real run.

**Read next:** [specifications](../specifications/README.md) to bind a script to a real request,
and [planning](../../docs/engine/planning.md) for the full contract of requests, replies and
scripts.
