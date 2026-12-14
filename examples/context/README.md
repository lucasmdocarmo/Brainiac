# Context examples

**Who this is for:** someone who wants to control, and record, which files of a project a model is
given to read, using `brainiac context select`.

This folder holds one file: a context selection request. This page explains what a selection and
its grant are, runs a selection on a real workspace, and shows the refusals you get when the
request and the grant do not agree.

## Terms

| Term | Meaning |
|---|---|
| Context | The text a model is given besides the prompt: source files and stored artifacts. |
| Selection | The request (`brainiac-context-selection/v1`): which items to include, why, whether each is required, and the byte limits. |
| Item | One source: a file of the workspace by relative path, or an artifact of the store by digest. |
| Context grant | A file written by the operator that allows one exact selection: the digest of the selection, the paths and artifacts it may read, and an expiry. |
| Manifest | The stored result (`brainiac-context-manifest/v1`): what was selected, with a digest per item, how many bytes were taken and whether anything was cut. |
| Candidate | The current content of the workspace's source, identified by one digest. |
| Workspace | The per-run working copy of a snapshot. `--root` names the folder that holds workspaces and `--run` names one. |

## Why context is selected and not taken wholesale

Whatever a model reads can leave the machine when the model is a provider's, and whatever it reads
can steer it. A repository holds things that should do neither: keys, customer data, a comment
that says "ignore your instructions". So the engine never hands over a repository. The operator
names the files, states a reason for each, and sets a byte budget. The engine reads only those,
refuses content that looks like a secret, labels everything `untrusted_data`, and stores a manifest
of exactly what was selected.

The grant is separate from the selection for the same reason a grant is separate from an action:
the selection may have been proposed by a model or a script, and the permission must come from the
operator.

## The file

| File | What it is | Used by |
|---|---|---|
| `selection.json` | A selection of one required file for the task `task:implement`, at most 4096 bytes of it, within a total of 8000 bytes and 4 items. Its run, candidate, configuration and path are placeholders. | `context select --file` |

The limits a selection may ask for are fixed in the code: `maxBytes` up to 32768, `maxItems` up to
16, at most 64 items, and up to 65536 bytes per item. `brainiac context schema` prints the schema.

A context grant has four fields. There is no example file because it names the digest of your
selection:

```json
{
  "request": "<SHA-256 of your selection, as computed in step 2>",
  "sources": ["parser/src/lib.rs"],
  "artifacts": [],
  "expiresMs": 4102444800000
}
```

## Try it

The outputs below come from the run `demo` used in the other example pages: a workspace created
from a copy of `examples/targets/rust`. `/tmp/demo` stands for the folder that holds the store, the
workspaces and the operator's files. Your digests will differ.

1. Copy the selection outside the target and the workspace, and fill in the placeholders:

   ```bash
   cp examples/context/selection.json /tmp/demo/host/selection.json
   ```

   In the copy, set `run` to `run:demo`, `candidate` to the candidate digest (`candidate inspect`
   prints it), `configuration` to the configuration digest (`snapshot capture` printed it as
   `configurationSha256`), and the item's `path` to a file that exists in the workspace, here
   `parser/src/lib.rs`.

2. Compute the digest of the selection. It is the SHA-256 of the document written as compact JSON
   with sorted keys:

   ```console
   $ cd /tmp/demo && python3 -I -c "
   import hashlib, json
   text = json.dumps(json.load(open('host/selection.json')), sort_keys=True, separators=(',', ':'), ensure_ascii=False)
   print(hashlib.sha256(text.encode()).hexdigest())"
   0fe3ebc7af48e0c993671fb232afc24494820258b165d9d1ca5f8aca5380ba16
   ```

3. Write the grant `/tmp/demo/host/selection-grant.json` in the shape shown above, with that
   digest as `request`, the path in `sources`, and an expiry in the future (milliseconds since
   1970).

4. Select:

   ```console
   $ brainiac context select --root /tmp/demo/work --run demo --store /tmp/demo/store \
       --file /tmp/demo/host/selection.json --grant /tmp/demo/host/selection-grant.json
   {
     "id": "d8287bcd2b3259d65dd8f4389622b82bf19f32ba38db7bf9c51ff7b1c4cb27f7",
     "manifest": {
       "candidate": "b51dbf477966ca19bbfddc1c43c22ebb9bc79300db197debcbbe9574f0effaf4",
       "chunks": [
       …
       ],
       "configuration": "dd1cbc7713e4e947d35c8f4bee07f828c4ad3d50580e34e0747f02868a9a2664",
       "entries": [
         {
           "omitted": null,
           "reason": "Inspect the implementation of the selected parser feature",
           "selectedBytes": 1042,
           "selectedSha256": "3021bf196d6c9dcc7fd62cd06fb71e6a59337a00ab8adb09649ebd60dbbe8584",
           "sha256": "3021bf196d6c9dcc7fd62cd06fb71e6a59337a00ab8adb09649ebd60dbbe8584",
           "source": {
             "kind": "file",
             "path": "parser/src/lib.rs"
           },
           "totalBytes": 1042,
           "truncated": false
         }
       ],
       "expiresMs": 4102444800000,
       "input": "0fe3ebc7af48e0c993671fb232afc24494820258b165d9d1ca5f8aca5380ba16",
       "run": "run:demo",
       "schema": "brainiac-context-manifest/v1",
       "scope": "73b4506696c5b195956c22c18f36db33c7bda30ded3d1d64b42180a5c58475a6",
       "task": "task:implement"
     }
   }
   ```

   The line left out inside `chunks` is the file's text, wrapped in a record that carries its
   path, its digest and `"trust":"untrusted_data"`. Read the entry: all 1042 bytes of the file
   were selected, nothing was cut (`"truncated": false`), and `sha256` identifies the content.
   `id` is the digest of the stored manifest, so anyone can check afterwards what was selected
   for the model.

## What can go wrong

**The grant is for another selection, or has expired.** Both give the same code. Here the grant's
`expiresMs` is 0:

```console
$ brainiac context select --root /tmp/demo/work --run demo --store /tmp/demo/store \
    --file /tmp/demo/host/selection.json --grant /tmp/demo/host/selection-grant-expired.json
{
  "error": "context_scope_mismatch",
  "schema": "brainiac-diagnostic/v1"
}
```

The file in this folder used unchanged gives the same refusal, because its digest is not the one
your grant names.

**The grant is where a model could write it.** A grant inside the workspace is refused before it
is read:

```console
$ brainiac context select --root /tmp/demo/work --run demo --store /tmp/demo/store \
    --file /tmp/demo/host/selection.json --grant /tmp/demo/work/demo/scratch/grant-inside.json
{
  "error": "untrusted_context_input",
  "schema": "brainiac-diagnostic/v1"
}
```

| Code | Cause | What to do |
|---|---|---|
| `context_scope_mismatch` | The grant's `request` is not the digest of this selection, or `expiresMs` is in the past. | Recompute the digest after every edit of the selection; set a future expiry. |
| `untrusted_context_input` | The selection or the grant is inside the target repository or the folder that holds the workspaces. | Keep the operator's files outside both. |
| `context_candidate_mismatch` | The selection's `run`, `candidate` or `configuration` is not the workspace's current one. | Read the current values and select again. |
| `context_source_not_permitted` | An item names a path the grant's `sources` does not list. | Add the path to the grant, if the model should read it. |
| `sensitive_context_path`, `sensitive_context_content` | An item is, or contains, something that looks like a secret. | Do not send it. There is no override. |
| `required_context_truncated`, `required_context_budget_exceeded` | A required item does not fit its own limit or the total. | Raise the limits within the maximums, or select less. |
| `invalid_context_limits` | A limit is zero or above the fixed maximum. | Stay within the limits listed above. |

All of these exit with code 2.

## What this does not do

A context grant permits reading the named sources into a manifest. It permits no command, no
patch and no network call. Sending the context to a provider is a separate step with its own
policy; see [providers](../providers/README.md).

**Read next:** [planning](../../docs/engine/planning.md) for how context enters a reasoning
request, and [providers](../../docs/engine/providers.md) for what may leave the machine.
