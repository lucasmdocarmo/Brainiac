# Specification examples

**Who this is for:** someone who wants to turn a feature request into a structured specification
with `brainiac spec`, using a scripted reply in place of a model.

This folder holds an operator's feature request and two scripted replies to it: one complete, one
with an open question. This page shows the two-step procedure (prepare, then plan), how to bind a
script to the prepared request, and what the result looks like in both cases.

## Terms

| Term | Meaning |
|---|---|
| Feature input | The operator's request (`brainiac-feature-input/v1`): the request in words, the needs with their ids, non-goals, constraints and questions. |
| Preparation | What `spec prepare` builds and stores: the reasoning request for this exact input, candidate and configuration, plus what the engine found in the project. |
| Request digest | The SHA-256 that identifies the prepared reasoning request. Printed as `requestDigest`. |
| Draft | The reply to the request (`brainiac-feature-draft/v1`): requirements with acceptance criteria, assumptions and open questions. A draft comes from a model or a script and is not trusted. |
| Specification | The stored result (`brainiac-feature-spec/v1`): the operator's input, the validated draft and the identities of everything it was built from. |
| Script | Prepared replies for the scripted backend; see [reasoning](../reasoning/README.md). |
| Workspace | The per-run working copy of a snapshot. `--root` names the directory that holds workspaces and `--run` names one. |

## Why two steps

A specification written by a model can quietly change what was asked: drop a need, invent a
decision, relax a project setting. So the engine separates what the operator said from what the
model proposes.

`spec prepare` runs first and involves no model. It reads the operator's input and the captured
project, fixes the settings a draft may not change (`protectedConstraints`), and builds the exact
request. `spec plan` then obtains a reply to that request and validates it against the input. The
request digest connects the two: a reply prepared for one request cannot be used for another.

## The files

| File | What it is | Used by |
|---|---|---|
| `parser-input.json` | The feature input: a bounded unsigned-decimal parser with two needs, `parse` and `reject`. | `spec prepare`, `spec plan` (`--file`) |
| `parser.script.json` | A script whose one step returns a complete draft. Its `request` is 64 zeros: a placeholder. | `spec plan` (`--script`) |
| `parser-draft.json` | The same draft as a readable file. For reading; no command takes it. | |
| `ambiguous.script.json` | A script whose draft contains an unconfirmed assumption and an open question. Placeholder `request`. | `spec plan` (`--script`) |
| `ambiguous-draft.json` | That draft as a readable file. | |

## Try it

The commands need a workspace. The steps that create one (copy a target project, `snapshot
capture`, `workspace create`) are in
[run the offline loop](../../docs/guides/run-the-offline-loop.md). The outputs below come from a
run named `demo` on a copy of `examples/targets/rust`, captured with
`blueprints/rust-native-planning.json`. `/tmp/demo` stands for the folder that holds the copy, the
store and the workspaces. Your digests will differ.

1. Copy the input and the scripts to a place outside the target and the workspace:

   ```bash
   mkdir -p /tmp/demo/host /tmp/demo/scripts
   cp examples/specifications/parser-input.json /tmp/demo/host/
   cp examples/specifications/parser.script.json examples/specifications/ambiguous.script.json /tmp/demo/scripts/
   ```

2. Prepare the request:

   ```console
   $ brainiac spec prepare --root /tmp/demo/work --run demo --store /tmp/demo/store \
       --file /tmp/demo/host/parser-input.json
   {
     "id": "c85cda9c4fb624ec8341f3c9b3b5c264b74298cd0f76b29295aada230a641c9e",
     "prepared": {
       "discovery": {
         "candidate": "b51dbf477966ca19bbfddc1c43c22ebb9bc79300db197debcbbe9574f0effaf4",
         …
         "purpose": "specify",
         "run": "run:demo",
         "task": "task:specify"
       },
       "schema": "brainiac-feature-preparation/v1",
       "skillLock": "597a0a224d82c66e26c7f5c028e60f41c6d3f7b951c65022fb762c6a1a2851e3"
     },
     "requestDigest": "1c9b6727894fdb585590b86f603b50c8bf35194f6c1fb7e0de58129ace8cae35"
   }
   ```

   `id` is the digest of the stored preparation. `requestDigest` is the value the script needs.

3. Bind the scripts. In each copied script, replace the 64 zeros in `steps[0].request` with the
   `requestDigest` from step 2. Change nothing else: the `output` text is already a complete reply.

4. Produce the specification:

   ```console
   $ brainiac spec plan --root /tmp/demo/work --run demo --store /tmp/demo/store \
       --file /tmp/demo/host/parser-input.json --bundle /tmp/demo/scripts --script parser.script.json
   {
     "id": "ab890a38ca3e98c1c5c01b97eb0b17a8b1b80ea5626b755c11a3f9210f44ed62",
     "report": {
       "issues": [],
       "reasoning": {
         "index": 0,
         "request": "1c9b6727894fdb585590b86f603b50c8bf35194f6c1fb7e0de58129ace8cae35",
         "response": "5ac2074fcba18f18047cba6c21ca53e1e52670459d97ac4f887c7b9af72a3397",
         "script": "a7c6ce8a52ea10989216d0baa82211727112e2218f58ff4364ff42806778cfa0"
       },
       "schema": "brainiac-feature-plan-result/v1",
       "specification": {
           …
           "requirements": [
             {
               "acceptance": [
                 {
                   "given": "A maximum of 18446744073709551615 and decimal input strings.",
                   "id": "AC-boundaries",
                   "method": "test",
         …
         "schema": "brainiac-feature-spec/v1",
         "skillLock": "597a0a224d82c66e26c7f5c028e60f41c6d3f7b951c65022fb762c6a1a2851e3",
         "task": "task:specify"
       },
       "status": "draft"
     }
   }
   ```

   `"status": "draft"` with `"issues": []` means the draft is structurally ready: every need of the
   operator maps to a requirement with acceptance criteria and nothing is left open. It does not
   mean the specification is approved or that any code exists. The top-level `id` is the digest of
   the stored specification; the task plan needs it next.

5. Try the ambiguous reply against the same preparation:

   ```console
   $ brainiac spec plan --root /tmp/demo/work --run demo --store /tmp/demo/store \
       --file /tmp/demo/host/parser-input.json --bundle /tmp/demo/scripts --script ambiguous.script.json
   {
     "id": "643af0b3a19200b54b1c8d62a5c91668e408b1711eb6eaac41e88b3ed64ad494",
     "report": {
       "issues": [
         {
           "code": "unconfirmed_requirement_assumption",
           "detail": "Mandatory requirement depends on unconfirmed assumptions.",
           "reference": "requirement:decimal",
           "source": "model-assumption"
         },
         {
           "code": "unconfirmed_assumption",
           "detail": "The public error contract may conflict with the client's required diagnostics.",
           "reference": "error-api",
           "source": "model-assumption"
         },
         {
           "code": "unresolved_model_gap",
           "detail": "Must callers distinguish overflow from invalid syntax?",
           "reference": "error-details",
           "source": "model-proposal"
         }
       ],
       "reasoning": {
         "index": 0,
         "request": "1c9b6727894fdb585590b86f603b50c8bf35194f6c1fb7e0de58129ace8cae35",
         "response": "3a8068371774cdfdc017dec296d0163159d91caae31f7cc4e2b51161d3efe8a6",
         "script": "40086694bf1657c44e54f6e29a413e9135067051c336992acbc2649526377f6c"
       },
       "schema": "brainiac-feature-plan-result/v1",
       "specification": {
       …
       "status": "needs_clarification"
     }
   }
   $ echo $?
   3
   ```

   The command worked, and the result is not usable yet: exit code 3. Each issue names what is
   open and where it came from. `model-assumption` and `model-proposal` mark statements the model
   made; they never become the operator's decisions by themselves.

## What can go wrong

**The script was not bound.** Running step 4 with the script as it is in this folder:

```console
$ brainiac spec plan --root /tmp/demo/work --run demo --store /tmp/demo/store \
    --file /tmp/demo/host/parser-input.json --bundle /tmp/demo/scripts0 --script parser.script.json
{
  "error": "reasoning_request_mismatch",
  "schema": "brainiac-diagnostic/v1"
}
```

| Code | Exit | Cause | What to do |
|---|---|---|---|
| `reasoning_request_mismatch` | 2 | The script's `request` is not the digest of the prepared request: still the placeholder, or prepared for another input, run or candidate. | Run `spec prepare` again and copy the new `requestDigest` into the script. |
| `untrusted_feature_input` | 2 | The input file is inside the target repository or the folder that holds the workspaces. | Keep the operator's files outside both. |
| `workspace_busy` | 2 | Another process holds the workspace. | Wait for it, or stop it. |
| status `needs_clarification` | 3 | The draft has assumptions or questions. | Answer them in a new revision of the input, then prepare and plan again. |

Changing the input, or changing a source file in the workspace, changes the request digest. The
old script then stops matching. That is the protection working: write the new digest into the
script only if the reply still fits the new request.

## What these files do not show

The replies are written by hand. They say nothing about how well a model would specify the
feature, and no implementation or test result is claimed by a draft.

**Read next:** [task plans](../task-plans/README.md) to turn the specification into tasks, and
[planning](../../docs/engine/planning.md) for every field of the input, the draft and the result.
