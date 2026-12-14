# Run the offline loop

**Who this is for:** an engineer who has built the `brainiac` binary and wants to take one small
change through the whole engine by hand, with no model and no network. No knowledge of the engine
is assumed.

You start with an empty directory and a tiny Rust project. You finish with a delivery bundle whose
status is `verified` and a diff you apply to a copy of the project. On the way you run every stage
of the engine once: inspect, snapshot, workspace, specification, task plan, workflow, patch, build,
tests, independent review, completion and export. The guide has 19 numbered steps. Each one says
what the command does and what its output means.

Every command below was run, in this order, on macOS 27.0 on Apple silicon with `bash` 3.2 and again
with `zsh` 5.9, and every output shown is what was printed. Two things are changed for print: the
scratch directory is written as `/tmp/demo`, and the repository is written as `/path/to/Brainiac`.
A line `…` marks output that was cut. Digests that depend on your machine (the toolchain, and
everything derived from it) differ on yours. So do digests that depend on the engine's own source:
the patch tool digest (`patchTool`, and `tool` in a patch action) is a hash of several engine source
files and `Cargo.lock`, so it changes with every engine change, and every identifier computed from
it (action digests, evidence and attempt identifiers of patch steps) changes with it. The tool
digest printed here is the one of version 0.5.0 as released; the identifiers derived from it were
recorded one build earlier. The engine's own work in this run takes under a minute;
the rest is typing.

## What "offline" means here

The engine never decides what the code should be. Something proposes a specification, a plan, an
action or a review, and the engine checks the proposal and carries it out under control. In
production that something is a model. In this guide it is a **script**: a JSON file that holds the
reply a model would have given, bound to the exact request it answers. The engine treats a scripted
reply exactly as it would treat a model's reply, so the whole loop runs without a network and
without cost.

You play three roles, and the engine keeps their files apart:

- **the proposer**: you write the scripted replies, the design text and the patch;
- **the operator**: you write the grants that allow each action, and the toolchain description;
- **the reviewer**: you supply the review and attest that it is independent.

## Terms

| Term | Meaning |
|---|---|
| Digest | 64 lowercase hexadecimal characters: the SHA-256 of some bytes. |
| Canonical digest | The SHA-256 of a JSON value written compactly with sorted keys. `jq -cSj . FILE \| shasum -a 256` computes it. |
| Bundle | A directory of configuration files that the engine reads by relative path. Here it is a copy of `examples/`. |
| Blueprint | The project's configuration file in the bundle: language, phases, limits, required checks. |
| Snapshot | An immutable copy of the selected project files plus the configuration, named by a digest. |
| Store | The directory that holds snapshots and planning results, each named by its digest. |
| Workspace | The copy of a snapshot that one run works in: `work/<run>/source`. The project itself is never changed. |
| Candidate | The current content of the workspace source, named by the candidate digest. |
| Script | A `brainiac-script/v1` file: a list of steps, each a request digest and the reply to give for it. |
| Specification | The engine's checked statement of what the feature requires, with acceptance criteria. |
| Task plan | The checked list of tasks (design, implement, verify, review) with roles, budgets and checks. |
| Workflow | The saved state of a run that is working through a task plan. |
| Guard | The engine's answer to "what may happen now", for example `ready` or `review_required`. |
| Resolved action | The exact action offered for admission: what it does, on which source state, with which tool. |
| Operator grant | A file written by the operator that allows one resolved action, named by its canonical digest. |
| Step packet | The file given to `workflow step`: one resolved action plus the work for the selected task. |
| Toolchain file | The operator's list of the compilers and linkers a check may run, each with its SHA-256. |
| Journal | The directory where the engine records every action attempt and keeps the evidence. |
| Delivery bundle | The file written by `workflow export`: the diff, the reports and the evidence of one run. |

## Before you start

| You need | Why |
|---|---|
| macOS | Build and test checks run under the macOS sandbox. The guide was run on Apple silicon. |
| The built binary | `target/debug/brainiac` in the repository. `cargo build --locked --offline` builds it. |
| `rustup` with toolchain 1.96.0 | The fixture project pins it in `rust-toolchain.toml`. |
| Xcode Command Line Tools | They provide `clang`, `ld` and the SDK that the Rust build links with. |
| `jq`, `shasum`, `patch` | The guide writes every JSON file with `jq` and computes digests with `shasum`. |

The guide makes seven directories under `demo/`:

| Directory | Holds | Written by |
|---|---|---|
| `bundle/` | Configuration: Blueprint, policies, skills, fixtures | you (a copy of `examples/`) |
| `project/` | The project to change | you; the engine only reads it |
| `store/` | Snapshots, specification and plan results | the engine |
| `work/` | The workspace of the run | the engine |
| `journal/` | Attempts, evidence, the delivery bundle | the engine |
| `host/` | Operator files: toolchain, grants, packets, saved outputs | you |
| `scripts/` | The scripted replies | you |

`host/` matters. The engine refuses a grant, a packet or a decision that lies inside `work/`,
`project/` or `journal/`, because a tool running in the workspace could have written it.

## Step 0: set the paths and check the tools

Set `REPO` to the repository root and put the binary on the path.

```console
$ export REPO=/path/to/Brainiac
$ export PATH="$REPO/target/debug:$PATH"
$ brainiac --version
brainiac 0.5.0
$ jq --version
jq-1.7.1-apple
$ rustup run 1.96.0 rustc --version
rustc 1.96.0 (ac68faa20 2026-05-25)
$ xcrun --show-sdk-path
/Library/Developer/CommandLineTools/SDKs/MacOSX.sdk
```

## Step 1: make the scratch directory

Copy the examples as the bundle and the Rust fixture as the project. The fixture is a workspace
with one crate, `parser`, that has one function, `parse_bounded(input, max)`, and two tests.

```console
$ mkdir demo && cd demo
$ cp -R "$REPO/examples" bundle
$ cp -R "$REPO/examples/targets/rust" project
$ mkdir work store journal host scripts
$ ls
bundle
host
journal
project
scripts
store
work
```

All later commands run from `demo/`.

## Step 2: inspect the project

`inspect` reads a project and reports what it finds. It changes nothing. It requires the project to
be the root of a Git work tree, and the copied fixture is a plain directory:

```console
$ brainiac inspect --project project; echo "exit=$?"
{
  "error": "expected_git_worktree_root"
}
exit=2
```

Exit status 2 means a refusal: nothing was done. A project that is already a Git repository needs
nothing more. For the fixture, the next two commands create the minimal layout of a Git work tree
by hand. (`git init project` is the usual way to make one. It was not used to produce this guide.)

```console
$ mkdir -p project/.git/objects project/.git/refs
$ printf 'ref: refs/heads/main\n' > project/.git/HEAD
$ brainiac inspect --project project | jq '{schema, revision, working_tree, present: [.observations[] | select(.state == "present") | .path]}'
{
  "schema": "brainiac-inventory/v1",
  "revision": null,
  "working_tree": "dirty",
  "present": [
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml"
  ]
}
```

The inventory says there is no commit (`revision` is `null`), there are files that no commit
covers (`dirty`), and three build files the engine recognises are present. The engine handles a
dirty tree by snapshotting the files it is told to include, as step 5 shows.

## Step 3: describe the toolchain

A check may run only programs the operator has named, each identified by the SHA-256 of its file.
The list is the toolchain file. `brainiac toolchain inspect --executable PATH` prints the identity
of one program, and the script below collects five of them. It also names the directories the
sandbox lets the tools read and the environment variables they get.

```bash
cat > host/make-toolchain.sh <<'EOF'
#!/bin/sh
# Writes host/toolchain.json: the pinned tools that checks may run.
set -eu
RUSTROOT=$(cd "$(dirname "$(rustup which --toolchain 1.96.0 rustc)")/.." && pwd -P)
CLT=/Library/Developer/CommandLineTools
SDK=$(cd "$(xcrun --show-sdk-path)" && pwd -P)
tool() { brainiac toolchain inspect --executable "$1"; }
jq -n \
  --argjson cargo   "$(tool "$RUSTROOT/bin/cargo")" \
  --argjson rustc   "$(tool "$RUSTROOT/bin/rustc")" \
  --argjson rustdoc "$(tool "$RUSTROOT/bin/rustdoc")" \
  --argjson cc      "$(tool "$CLT/usr/bin/clang")" \
  --argjson ld      "$(tool "$CLT/usr/bin/ld")" \
  --arg rustroot "$RUSTROOT" --arg clt "$CLT" --arg sdk "$SDK" '{
    apiVersion: "brainiac-toolchain/v1",
    tools: {cargo: $cargo, rustc: $rustc, rustdoc: $rustdoc, cc: $cc, ld: $ld},
    readRoots: [$rustroot, $clt, "/private/etc/ssl/openssl.cnf"],
    environment: {
      SDKROOT: $sdk,
      OPENSSL_CONF: "/dev/null",
      CC: ($clt + "/usr/bin/clang"),
      CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER: ($clt + "/usr/bin/clang")
    },
    rustChannel: "1.96.0"
  }' > host/toolchain.json
EOF
```

```console
$ sh host/make-toolchain.sh
$ jq '{apiVersion, tools: (.tools | map_values(.sha256)), rustChannel}' host/toolchain.json
{
  "apiVersion": "brainiac-toolchain/v1",
  "tools": {
    "cargo": "fec239e6b74df873f54ef52912bfcfcc8d8414bc14a7ae1e0be80460bae72841",
    "rustc": "c5922366bfe3d6d028a65d626f4e629b3adad066995cf0b60c8a4b617bba5ffe",
    "rustdoc": "702eb65b0e89c984a8466468d41c0e82fb6db5396a5bdd47d25c053fc346287f",
    "cc": "1590ac950a3d627817d09ade5cb60b2115f17a72182a3141e010b4bcc482a0c9",
    "ld": "374d9f0713bce2c8a9e1e82bde51615d5433516a10d99b63107eb6ee70542e4c"
  },
  "rustChannel": "1.96.0"
}
$ TOOLCHAIN=$(jq -cSj . host/toolchain.json | shasum -a 256 | cut -d' ' -f1)
$ echo "$TOOLCHAIN"
7a680bad9f604f87d6f8d83734fdef4194d7890169dc03a16cbd9acb9d4d06b3
```

`TOOLCHAIN` is the canonical digest of the toolchain file. The engine computes the same value, and
evidence produced by a check is bound to it. The file is explained in
[actions and checks](../engine/actions-and-checks.md).

## Step 4: adapt three files of the bundle

The fixtures in `examples/` are templates. Three of them need a value that only your run knows.

1. **The source policy** says which project paths go into the snapshot. The fixture policy does not
   list the `parser` directory, so replace it.
2. **The verification profile** says which checks completion requires and which toolchain must have
   produced them. Its `toolchain` field is all zeros in the fixture.
3. **The Blueprint** does not name a verification profile, so `workflow complete` would refuse with
   `governance_not_configured`. It also limits the run to 1,800 seconds. That clock runs while you
   type, so raise it to 8 hours.

```bash
cat > bundle/policies/source.json <<'EOF'
{
  "apiVersion": "brainiac-snapshot-policy/v1",
  "include": ["parser", "Cargo.toml", "Cargo.lock", "rust-toolchain.toml"],
  "exclude": []
}
EOF
jq --arg t "$TOOLCHAIN" '.toolchain = $t' "$REPO/examples/governance/verification.json" > bundle/governance/verification.json
jq '.governance.checks = "governance/verification.json" | .execution.wallTimeSeconds = 28800' "$REPO/examples/blueprints/rust-native-planning.json" > bundle/blueprints/rust-native-planning.json
```

`blueprint check` validates the Blueprint together with the phase plan it uses:

```console
$ brainiac blueprint check --bundle bundle --file blueprints/rust-native-planning.json --plan plans/feature.json
{
  "blueprintSha256": "d4fb5987c9d48a0f58f95791dd4cf9161857047f81501f9fc35c7e8d3bc28eb2",
  "order": [
    "inspect",
    "specify",
    "design",
    "implement",
    "verify",
    "review",
    "deliver"
  ],
  "planSha256": "904e58780bcce034a9bb205c8ff19fec67f7e85f67c0e455b635fb347ebf2e39",
  "schema": "brainiac-semantic-check/v1",
  "workflowSha256": "4db8205844c509b4bc3256a127ad526c8f827fa93a0dc1eec14c6b2f2a0ab8e5"
}
```

`order` is the sequence of phases the Blueprint commits to. The three digests identify the exact
files that were checked.

## Step 5: capture a snapshot

A snapshot freezes the selected project files and every configuration file the Blueprint refers to.
From here on the run reads these frozen copies, not `bundle/` or `project/`.

```console
$ brainiac snapshot capture --project project --bundle bundle --file blueprints/rust-native-planning.json --plan plans/feature.json --policy policies/source.json --store store > host/snapshot.json; echo "exit=$?"
exit=0
$ cat host/snapshot.json
{
  "configurationFiles": 16,
  "configurationSha256": "e0df14a628802fa37eb39d3f7c9a3dddd9fb8fe92985f21996fdcdd5f14f1df1",
  "exclusions": [],
  "id": "4e1e3522c806a415fe8cb7922247fdbbe5c395adb29d7412b18905aa2e4ff9bc",
  "schema": "brainiac-snapshot-receipt/v1",
  "sourceFiles": 5,
  "sourceSha256": "ea45254c1b15a04625f258f72abf71f338e4ec0e146530d7fa89e123b6a09427"
}
```

`id` names the snapshot in the store. `configurationSha256` is the **configuration digest**: every
action and every piece of evidence in this run carries it. Five source files and sixteen
configuration files were frozen.

## Step 6: create the workspace

```console
$ brainiac workspace create --root work --run demo --store store --snapshot "$(jq -r .id host/snapshot.json)"
{
  "configuration": "e0df14a628802fa37eb39d3f7c9a3dddd9fb8fe92985f21996fdcdd5f14f1df1",
  "device": 16777232,
  "inode": 129927958,
  "project": "/tmp/demo/project",
  "run": "demo",
  "schema": "brainiac-workspace/v1",
  "snapshot": "4e1e3522c806a415fe8cb7922247fdbbe5c395adb29d7412b18905aa2e4ff9bc",
  "state": "ready"
}
$ ls work/demo work/demo/source
work/demo:
build
lease
owner.json
scratch
source

work/demo/source:
Cargo.lock
Cargo.toml
parser
rust-toolchain.toml
```

The run is named `demo`. `source/` is the copy the run changes. `build/` and `scratch/` are the only
places a check may write. `lease` is the lock file that lets one process at a time own the run.

`candidate inspect` prints the state of `source/`:

```console
$ brainiac candidate inspect --root work --run demo | jq '{schema, candidate, configuration, files: (.files | keys), patchTool}'
{
  "schema": "brainiac-candidate/v1",
  "candidate": "b51dbf477966ca19bbfddc1c43c22ebb9bc79300db197debcbbe9574f0effaf4",
  "configuration": "e0df14a628802fa37eb39d3f7c9a3dddd9fb8fe92985f21996fdcdd5f14f1df1",
  "files": [
    "Cargo.lock",
    "Cargo.toml",
    "parser/Cargo.toml",
    "parser/src/lib.rs",
    "rust-toolchain.toml"
  ],
  "patchTool": "116892114efc856e0a307ea6df10a84a88718ce717a7193641662056e3b3a255"
}
```

`candidate` is the candidate digest. It changes when a source file changes, and only then.
`patchTool` is the digest that names the engine's own patch tool; step 11 needs it.

## Step 7: produce the specification

The specification stage turns a feature request into requirements with acceptance criteria. It has
two commands. `spec prepare` reads the feature input and prints the request the engine would send
to a model, with its digest. `spec plan` takes a reply and checks it.

The feature input is the fixture `specifications/parser-input.json`: "Add a bounded
unsigned-decimal parser. Reject malformed text and values above the caller limit."

```console
$ cp bundle/specifications/parser-input.json host/spec-input.json
$ brainiac spec prepare --root work --run demo --store store --file host/spec-input.json > host/spec-prepare.json; echo "exit=$?"
exit=0
$ jq '{id, requestDigest, purpose: .prepared.request.purpose}' host/spec-prepare.json
{
  "id": "0d0a57269ed5007b99b06b90fa15e63724731489005f42cc7fbdf03affeee526",
  "requestDigest": "783879191065e7291d25b6a7cdd0b602ed1cf80e7444d03c765ea4d449f6bd4e",
  "purpose": "specify"
}
```

The fixture `specifications/parser.script.json` holds a reply. A script step answers one request
only, named by digest, so write the digest from `spec prepare` into the script. `script check`
validates the result.

```console
$ jq --arg r "$(jq -r .requestDigest host/spec-prepare.json)" '.steps[0].request = $r' bundle/specifications/parser.script.json > scripts/spec.script.json
$ brainiac script check --bundle scripts --file spec.script.json
{
  "mode": "proposal-only",
  "name": "parser-specification",
  "schema": "brainiac-script-check/v1",
  "script": "34c978d2dd666882ffb5428a7896d2e5bf6484a4e6d92974ca7f4f34623bab1b",
  "steps": 1
}
```

`proposal-only` states what a script is: it can propose, and it cannot act.

```console
$ brainiac spec plan --root work --run demo --store store --file host/spec-input.json --bundle scripts --script spec.script.json > host/spec.json; echo "exit=$?"
exit=0
$ jq '{id, schema: .report.schema, status: .report.status, issues: .report.issues, requirements: [.report.specification.proposed.requirements[] | {id, acceptance: [.acceptance[].id]}]}' host/spec.json
{
  "id": "98f1ed99cf33cf3f88f5f096119a3fe8042515e470666a076a8a018b73ba1695",
  "schema": "brainiac-feature-plan-result/v1",
  "status": "draft",
  "issues": [],
  "requirements": [
    {
      "id": "requirement:decimal",
      "acceptance": [
        "AC-boundaries",
        "AC-caller-limit"
      ]
    }
  ]
}
```

Status `draft` with no issues means the reply passed every check. The result is stored under `id`.
There is one requirement with two acceptance criteria; step 16 shows them covered by a test.
[Planning](../engine/planning.md) explains both planning stages.

## Step 8: produce the task plan

The task plan stage works the same way: prepare, bind the script, generate. The plan input names
the specification by the `id` from step 7.

```console
$ jq --arg s "$(jq -r .id host/spec.json)" '.specification = $s' bundle/task-plans/parser-input.json > host/plan-input.json
$ brainiac plan prepare --root work --run demo --store store --file host/plan-input.json > host/plan-prepare.json; echo "exit=$?"
exit=0
$ jq '{id, requestDigest}' host/plan-prepare.json
{
  "id": "8718a03cefa75641fe8479628a6ac4fd4918a62354a5bc44ffd5dff1e18ff4eb",
  "requestDigest": "22d52a7bcb39fe1100938d2f90c2abd59aa2ac94bf53b378daf7e26bf8b6f959"
}
```

The fixture reply gives each task 60 seconds. A task's clock starts at its first step and keeps
running between commands, so the next command also raises every task budget to 3,600 seconds. Four
tasks with two attempts each then need 28,800 seconds, which is the run limit set in step 4. A plan
that asks for more than the run limit is rejected.

```console
$ jq --arg r "$(jq -r .requestDigest host/plan-prepare.json)" '.steps[0].request = $r | .steps[0].output |= (fromjson | .body.task_plan.tasks[].budget.wallTimeSeconds = 3600 | tojson)' bundle/task-plans/parser.script.json > scripts/plan.script.json
$ brainiac plan generate --root work --run demo --store store --file host/plan-input.json --bundle scripts --script plan.script.json > host/plan.json; echo "exit=$?"
exit=0
$ jq '{id, schema: .report.schema, status: .report.status, order: .report.plan.order, requiredChecks: .report.plan.requiredChecks, wallTimeSeconds: .report.plan.wallTimeSeconds, repairLimit: .report.plan.repairLimit}' host/plan.json
{
  "id": "d83112161973e8e2e78e4cd5c2d30e40a84b048f27e1e40f0613ead554fa36c5",
  "schema": "brainiac-task-plan-result/v1",
  "status": "draft",
  "order": [
    "task:design",
    "task:implement",
    "task:verify",
    "task:review"
  ],
  "requiredChecks": [
    "behavior-tests",
    "build",
    "requirement-coverage",
    "review"
  ],
  "wallTimeSeconds": 28800,
  "repairLimit": 3
}
```

The plan has four tasks, each depending on the one before:

| Task | Role | Declared checks | What satisfies it |
|---|---|---|---|
| `task:design` | `designer` | none | A stored design note |
| `task:implement` | `implementer` | none | An applied patch |
| `task:verify` | `tester` | `build`, `behavior-tests` | A passing build check and a passing test check |
| `task:review` | `reviewer` | `review`, `requirement-coverage` | A recorded review with nothing open |

## Step 9: start the workflow

The `workflow` commands share four options. A shell function saves typing them:

```bash
wf() { op=$1; shift; brainiac workflow "$op" --root work --run demo --journal journal --store store "$@"; }  # OP: start|status|next|step|...
```

`wf status` is `brainiac workflow status` with those options, and so on. Before a plan is
activated there is nothing to report:

```console
$ wf status; echo "exit=$?"
{
  "error": "workflow_not_started",
  "schema": "brainiac-diagnostic/v1"
}
exit=2
```

`workflow start` activates the plan from step 8:

```console
$ wf start --plan "$(jq -r .id host/plan.json)" > host/start.json; echo "exit=$?"
exit=0
$ jq '{schema, generation, sequence, guard, tasks: (.state.progress | map_values(.status)), wallLimitMs: .state.wallLimitMs, lastTransition: .state.lastTransition}' host/start.json
{
  "schema": "brainiac-workflow-report/v1",
  "generation": 2,
  "sequence": 1,
  "guard": {
    "kind": "ready",
    "task": "task:design"
  },
  "tasks": {
    "task:design": "pending",
    "task:implement": "pending",
    "task:review": "pending",
    "task:verify": "pending"
  },
  "wallLimitMs": 28800000,
  "lastTransition": {
    "invalidated": "all task execution states; history retained",
    "kind": "activate",
    "plan": "d83112161973e8e2e78e4cd5c2d30e40a84b048f27e1e40f0613ead554fa36c5"
  }
}
```

This is the workflow report. Two fields drive everything that follows:

- `guard` says what may happen now: the run is `ready` for work on `task:design`.
- `sequence` numbers the saved state. Every file you hand to the workflow names the sequence it was
  written for, and a file written for an older state is refused.

[Supervision and completion](../engine/supervision-and-completion.md) lists every guard and every
transition.

## Step 10: the design step, with a scripted turn

Each step of the workflow needs three things: a **resolved action**, a **grant** for exactly that
action, and a **packet** that carries the action and the work.

First a helper for the operator's part. It writes a grant that allows one action and nothing wider:
the four scopes of the grant list only the effects, resources and timeout that this action uses, and
`action_digest` is the canonical digest of the action file. `expires_at_ms` is 1 January 2100.

```bash
cat > host/grant.sh <<'EOF'
#!/bin/sh
# Usage: sh host/grant.sh ACTION.json REVIEWED > GRANT.json     (REVIEWED is true or false)
# Writes an operator grant that allows exactly the resolved action in ACTION.json.
set -eu
DIGEST=$(jq -cSj . "$1" | shasum -a 256 | cut -d' ' -f1)
jq --arg digest "$DIGEST" --argjson reviewed "$2" '
  {effects: .proposal.effects, resources: .resources, max_timeout_ms: .timeout_ms,
   approval_required: false, isolation: ["filesystem", "network", "process_tree"]} as $scope
  | {grant: "grant:demo", revision: 1, expires_at_ms: 4102444800000, revoked: false,
     host: $scope, project: $scope, run: $scope, backend: $scope,
     snapshot: .proposal.snapshot, configuration: .configuration, run_id: .proposal.run,
     action_digest: $digest, redactions: [], reviewed_command: $reviewed}' "$1"
EOF
```

`workflow next` prints what the engine would ask a model at this point:

```console
$ wf next > host/next.json; echo "exit=$?"
exit=0
$ jq '{schema, ticket, requestDigest, purpose: .request.purpose, prompt: .request.prompt, context: [.request.context[] | .[0:48]]}' host/next.json
{
  "schema": "brainiac-workflow-next/v1",
  "ticket": {
    "generation": 3,
    "plan": "d83112161973e8e2e78e4cd5c2d30e40a84b048f27e1e40f0613ead554fa36c5",
    "sequence": 1,
    "task": "task:design"
  },
  "requestDigest": "a0a6976588100f63892ffe3be84a9aeb880760a16aec3454960780a637c36518",
  "purpose": "act",
  "prompt": "Propose only the next typed action for this selected task. The host owns scheduling, permissions and completion. Plan d83112161973e8e2e78e4cd5c2d30e40a84b048f27e1e40f0613ead554fa36c5, epoch 1, sequence 1. No model statement can satisfy a gate.",
  "context": [
    "Untrusted skill text: skills/native/decompositio",
    "Untrusted skill text: skills/native/rust/SKILL.m",
    "Untrusted skill text: skills/native/test-design/",
    "Selected task and required outputs:\n{\"id\":\"task:",
    "Protected project constraints:\n{\"authority\":\"unc"
  ]
}
```

The `ticket` names the selected task and the sequence. The `request` is the whole input a model
would get: a fixed prompt and five context items (three skill texts, the task, and the project
constraints). `requestDigest` identifies it.

Now the proposer's part. A designer task accepts one kind of work: a design note. Write the note,
then the action that records it. The action names the note by the SHA-256 of its exact bytes, so
write the file without a trailing newline.

```console
$ printf '%s' 'Keep the parse_bounded signature. Add the caller-limit assertions for 9 and 10 against a maximum of 9 to the existing boundary test.' > host/design.txt
$ CONTENT=$(shasum -a 256 host/design.txt | cut -d' ' -f1)
$ DESIGN_TOOL=$(printf '%s' 'brainiac-record-design/v1' | shasum -a 256 | cut -d' ' -f1)
$ jq -n --arg content "$CONTENT" --arg tool "$DESIGN_TOOL" --slurpfile next host/next.json '{
  proposal: {id: "action:design-1", task: "task:design", run: "run:demo",
             snapshot: $next[0].request.candidate,
             operation: {"record-design/v1": {content: $content}},
             effects: ["export_evidence"]},
  configuration: $next[0].request.configuration, tool: $tool, artifact: $content,
  environment: "local", resources: [{area: "evidence", name: "design"}], timeout_ms: 1000}' > host/design-action.json
$ cat host/design-action.json
{
  "proposal": {
    "id": "action:design-1",
    "task": "task:design",
    "run": "run:demo",
    "snapshot": "b51dbf477966ca19bbfddc1c43c22ebb9bc79300db197debcbbe9574f0effaf4",
    "operation": {
      "record-design/v1": {
        "content": "69f0a9683e91c7a835cde028cb37b845874f83f47fd8cd357cf97325c43b1f90"
      }
    },
    "effects": [
      "export_evidence"
    ]
  },
  "configuration": "e0df14a628802fa37eb39d3f7c9a3dddd9fb8fe92985f21996fdcdd5f14f1df1",
  "tool": "7a63659c0cc6d2b6d8f7343105e87f121cf20eb378a0f90a1024cd087d3ad6d8",
  "artifact": "69f0a9683e91c7a835cde028cb37b845874f83f47fd8cd357cf97325c43b1f90",
  "environment": "local",
  "resources": [
    {
      "area": "evidence",
      "name": "design"
    }
  ],
  "timeout_ms": 1000
}
```

| Field | Value in a design action |
|---|---|
| `proposal.id` | A new action id. An id is used once per run. |
| `proposal.task`, `proposal.run` | The selected task, and `run:` followed by the run name. |
| `proposal.snapshot` | The current candidate digest. |
| `proposal.operation` | `record-design/v1` with the digest of the note. |
| `proposal.effects` | `export_evidence`: the only thing this action does is store evidence. |
| `configuration` | The configuration digest of the run. |
| `tool` | The SHA-256 of the text `brainiac-record-design/v1`. |
| `artifact` | The digest of the note again. |
| `resources` | The evidence area, name `design`. |
| `timeout_ms` | Reserved from the task's and the run's time budget. |

The operator grants exactly this action:

```console
$ sh host/grant.sh host/design-action.json false > host/design-grant.json
$ jq '{grant, expires_at_ms, revoked, host, action_digest, reviewed_command}' -c host/design-grant.json
{"grant":"grant:demo","expires_at_ms":4102444800000,"revoked":false,"host":{"effects":["export_evidence"],"resources":[{"area":"evidence","name":"design"}],"max_timeout_ms":1000,"approval_required":false,"isolation":["filesystem","network","process_tree"]},"action_digest":"d115b16d5efad341485812461f00c42f20c3444a8288013137d8838cc14e2824","reviewed_command":false}
```

This step also shows where a model's reply enters. The script below is the "model": one step,
bound to the `requestDigest` from `workflow next`, whose reply proposes the action. The supervisor
replays it and accepts the step only if the reply proposes exactly the action in the packet. The
grant is still required: a reply allows nothing.

```console
$ jq -n --slurpfile next host/next.json --slurpfile action host/design-action.json '{
  apiVersion: "brainiac-script/v1", name: "design-turn",
  steps: [{request: $next[0].requestDigest,
           output: ({schema: "brainiac-protocol/v1", body: {request: $action[0].proposal}} | tojson)}]}' > host/design-script.json
$ cat host/design-script.json
{
  "apiVersion": "brainiac-script/v1",
  "name": "design-turn",
  "steps": [
    {
      "request": "a0a6976588100f63892ffe3be84a9aeb880760a16aec3454960780a637c36518",
      "output": "{\"schema\":\"brainiac-protocol/v1\",\"body\":{\"request\":{\"id\":\"action:design-1\",\"task\":\"task:design\",\"run\":\"run:demo\",\"snapshot\":\"b51dbf477966ca19bbfddc1c43c22ebb9bc79300db197debcbbe9574f0effaf4\",\"operation\":{\"record-design/v1\":{\"content\":\"69f0a9683e91c7a835cde028cb37b845874f83f47fd8cd357cf97325c43b1f90\"}},\"effects\":[\"export_evidence\"]}}}"
    }
  ]
}
```

The packet joins the parts. Its `script` field holds the script file as one string. The steps after
this one set `script` to `null`: the operator then submits the action directly.

```console
$ jq -n --slurpfile next host/next.json --slurpfile action host/design-action.json --rawfile text host/design.txt --rawfile script host/design-script.json '{
  apiVersion: "brainiac-workflow-packet/v1", sequence: $next[0].ticket.sequence, task: "task:design",
  action: $action[0], work: {design: {content: $text}}, script: $script}' > host/design-packet.json
$ jq 'del(.action) | .script |= (.[0:60] + "...")' host/design-packet.json
{
  "apiVersion": "brainiac-workflow-packet/v1",
  "sequence": 1,
  "task": "task:design",
  "work": {
    "design": {
      "content": "Keep the parse_bounded signature. Add the caller-limit assertions for 9 and 10 against a maximum of 9 to the existing boundary test."
    }
  },
  "script": "{\n  \"apiVersion\": \"brainiac-script/v1\",\n  \"name\": \"design-tu..."
}
```

Run the step:

```console
$ wf step --file host/design-packet.json --grant host/design-grant.json > host/design-step.json; echo "exit=$?"
exit=0
$ jq '{schema, guard: .workflow.guard, sequence: .workflow.sequence, design: .workflow.state.progress["task:design"]}' host/design-step.json
{
  "schema": "brainiac-workflow-step/v1",
  "guard": {
    "kind": "ready",
    "task": "task:implement"
  },
  "sequence": 3,
  "design": {
    "attemptStartedMs": 1797251450402,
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
  }
}
```

The design task is `satisfied`, and the guard moved to `task:implement`. The sequence went from 1
to 3 because a step saves twice: the intent before the action and the result after it. `outputs`
names the attempt whose evidence holds the note.

## Step 11: the patch step

A patch is a list of whole-file replacements against a named candidate. Ask for the next ticket,
make the new file content, and write the patch. The change adds two assertions to the existing test
`boundaries`: 9 is accepted with a limit of 9, and 10 is rejected.

```console
$ wf next > host/next.json; echo "exit=$?"
exit=0
$ jq -c '.ticket' host/next.json
{"generation":5,"plan":"d83112161973e8e2e78e4cd5c2d30e40a84b048f27e1e40f0613ead554fa36c5","sequence":3,"task":"task:implement"}
$ sed 's|    fn boundaries() {|    fn boundaries() {\
        assert_eq!(parse_bounded("9", 9), Some(9));\
        assert_eq!(parse_bounded("10", 9), None);|' work/demo/source/parser/src/lib.rs > host/lib.rs
$ diff work/demo/source/parser/src/lib.rs host/lib.rs
23a24,25
>         assert_eq!(parse_bounded("9", 9), Some(9));
>         assert_eq!(parse_bounded("10", 9), None);
```

The patch names the candidate it applies to (`base`), and for each file the digest of the current
content (`before`) and the full new text (`after`). `patch preview` checks it against the workspace
without changing anything and prints the patch digest.

```console
$ BEFORE=$(shasum -a 256 work/demo/source/parser/src/lib.rs | cut -d' ' -f1)
$ jq -n --arg before "$BEFORE" --slurpfile next host/next.json --rawfile after host/lib.rs '{
  apiVersion: "brainiac-patch/v1", base: $next[0].request.candidate,
  changes: [{path: "parser/src/lib.rs", before: $before, after: $after, executable: false}]}' > host/patch.json
$ brainiac patch preview --root work --run demo --file host/patch.json > host/patch-preview.json; echo "exit=$?"
exit=0
$ jq '{schema, format, patch, tool, paths: [.changes[].path]}' host/patch-preview.json
{
  "schema": "brainiac-patch-preview/v1",
  "format": "whole-file-replacement",
  "patch": "2ddaaec567fbd2731dbc7e53679455de1df199ab35c17e11aee891c3fb202664",
  "tool": "116892114efc856e0a307ea6df10a84a88718ce717a7193641662056e3b3a255",
  "paths": [
    "parser/src/lib.rs"
  ]
}
```

The patch action has the operation `patch/v1` with the patch digest, the effects `read_source` and
`patch_source`, and one read resource and one patch resource for the file. Its `tool` is the patch
tool digest from the preview. Then come the grant and the packet, this time without a script.

```bash
jq -n --slurpfile next host/next.json --slurpfile preview host/patch-preview.json '{
  proposal: {id: "action:implement-1", task: "task:implement", run: "run:demo",
             snapshot: $next[0].request.candidate,
             operation: {"patch/v1": {diff: $preview[0].patch}},
             effects: ["read_source", "patch_source"]},
  configuration: $next[0].request.configuration, tool: $preview[0].tool, artifact: $preview[0].patch,
  environment: "local",
  resources: [{area: "source_read", name: "parser/src/lib.rs"},
              {area: "source_patch", name: "parser/src/lib.rs"}],
  timeout_ms: 1000}' > host/patch-action.json
sh host/grant.sh host/patch-action.json false > host/patch-grant.json
jq -n --slurpfile next host/next.json --slurpfile action host/patch-action.json --slurpfile patch host/patch.json '{
  apiVersion: "brainiac-workflow-packet/v1", sequence: $next[0].ticket.sequence, task: "task:implement",
  action: $action[0], work: {patch: $patch[0]}, script: null}' > host/patch-packet.json
```

A grant allows one action. The grant from step 10 does not open this one:

```console
$ wf step --file host/patch-packet.json --grant host/design-grant.json; echo "exit=$?"
{
  "error": "operator_action_mismatch",
  "schema": "brainiac-diagnostic/v1"
}
exit=2
```

With its own grant the patch is applied:

```console
$ wf step --file host/patch-packet.json --grant host/patch-grant.json > host/patch-step.json; echo "exit=$?"
exit=0
$ jq '{schema, guard: .workflow.guard, sequence: .workflow.sequence, candidate: .workflow.state.candidate}' host/patch-step.json
{
  "schema": "brainiac-workflow-step/v1",
  "guard": {
    "kind": "ready",
    "task": "task:verify"
  },
  "sequence": 5,
  "candidate": "c3af2218e3c5c212a3c11bf4d248d3abdf5690ad1c99b8c22717515f895e9d72"
}
```

The candidate digest changed: the workspace now holds new source. From this moment only checks
that run on candidate `c3af2218…` count.

A packet works once. Sending the same one again is refused, because it names sequence 3 and the
run is at 5:

```console
$ wf step --file host/patch-packet.json --grant host/patch-grant.json; echo "exit=$?"
{
  "error": "workflow_packet_mismatch",
  "schema": "brainiac-diagnostic/v1"
}
exit=2
```

The change is in the workspace and not in the project:

```console
$ grep -c 'parse_bounded("10", 9)' work/demo/source/parser/src/lib.rs project/parser/src/lib.rs
work/demo/source/parser/src/lib.rs:1
project/parser/src/lib.rs:0
```

## Step 12: the build check and the test check

The tester task declares two checks, `build` and `behavior-tests`. You do not write a command line
for a check. You write a small options file, and `check plan` derives the exact command from the
project and the toolchain file.

```bash
cat > host/build-options.json <<'EOF'
{
  "apiVersion": "brainiac-check-options/v1",
  "adapter": "cargo",
  "phase": "build",
  "dependencies": [],
  "action": "action:build-1",
  "task": "task:verify",
  "buildDirectory": "build-1-out",
  "scratchDirectory": "build-1-tmp",
  "timeoutMs": 120000,
  "outputLimit": 65536,
  "preset": null,
  "arguments": [],
  "explicitTool": null
}
EOF
```

`action` is the id the new action gets. `buildDirectory` and `scratchDirectory` are names created
under the workspace's `build/` and `scratch/`. `timeoutMs` is the time the check may take.

```console
$ brainiac check plan --root work --run demo --file host/build-options.json --toolchain host/toolchain.json > host/build-plan.json; echo "exit=$?"
exit=0
$ jq '{actionDigest, argv: .check.command.argv, isolation: .check.command.isolation, sourceReads: .check.command.sourceReads, operation: .request.proposal.operation, effects: .request.proposal.effects, tool: .request.tool}' host/build-plan.json
{
  "actionDigest": "0ec498c810ae5b13b84c8b1405dd158f62cdc7212dbe5ad40aad201441fe8acf",
  "argv": [
    "build",
    "--frozen",
    "--message-format=json"
  ],
  "isolation": "macos-reviewed-toolchain/v1",
  "sourceReads": [
    "Cargo.lock",
    "Cargo.toml",
    "parser",
    "rust-toolchain.toml"
  ],
  "operation": {
    "check/v1": {
      "adapter": "cargo",
      "profile": "project-declared-cargo"
    }
  },
  "effects": [
    "read_source",
    "execute_process"
  ],
  "tool": "7a680bad9f604f87d6f8d83734fdef4194d7890169dc03a16cbd9acb9d4d06b3"
}
```

`check plan` runs nothing. Its output has three parts: `check` (the exact command: here `cargo
build --frozen --message-format=json`, in the sandbox profile `macos-reviewed-toolchain/v1`),
`request` (the resolved action for it) and `actionDigest` (the canonical digest of that action).
`tool` is the toolchain digest from step 3. `--frozen` keeps Cargo off the network.

The second helper splits a plan into the three files a step needs. It sets `reviewed_command` to
`true` in the grant: running a process needs the operator's statement that the command was read.

```bash
cat > host/check-packet.sh <<'EOF'
#!/bin/sh
# Usage: sh host/check-packet.sh NAME
# Reads host/NAME-plan.json (the output of `check plan`) and writes
# host/NAME-action.json, host/NAME-grant.json and host/NAME-packet.json.
set -eu
SEQ=$(brainiac workflow status --root work --run demo --journal journal --store store | jq .sequence)
jq .request "host/$1-plan.json" > "host/$1-action.json"
sh host/grant.sh "host/$1-action.json" true > "host/$1-grant.json"
jq --argjson seq "$SEQ" '{apiVersion: "brainiac-workflow-packet/v1", sequence: $seq,
  task: .request.proposal.task, action: .request, work: {check: .check}, script: null}' \
  "host/$1-plan.json" > "host/$1-packet.json"
EOF
```

Run the build:

```console
$ sh host/check-packet.sh build
$ wf step --file host/build-packet.json --grant host/build-grant.json > host/build-step.json; echo "exit=$?"
exit=0
$ jq '{guard: .workflow.guard, sequence: .workflow.sequence, verify: .workflow.state.progress["task:verify"] | {status, steps, checks}}' host/build-step.json
{
  "guard": {
    "kind": "ready",
    "task": "task:verify"
  },
  "sequence": 7,
  "verify": {
    "status": "pending",
    "steps": 1,
    "checks": {
      "build": "attempt:wf-3b6e7e5f2bcb602f380d1c4fa86869a1d0cb835fce5a37d1"
    }
  }
}
```

The build passed: `checks.build` names the attempt that proves it. The task stays `pending`
because it also declares `behavior-tests`. The test check differs in three things: its phase, its
names, and a dependency on the build action.

```console
$ jq '.phase = "test" | .dependencies = ["action:build-1"] | .action = "action:test-1" | .buildDirectory = "test-1-out" | .scratchDirectory = "test-1-tmp"' host/build-options.json > host/test-options.json
$ brainiac check plan --root work --run demo --file host/test-options.json --toolchain host/toolchain.json > host/test-plan.json; echo "exit=$?"
exit=0
$ sh host/check-packet.sh test
$ wf step --file host/test-packet.json --grant host/test-grant.json > host/test-step.json; echo "exit=$?"
exit=3
$ jq '{guard: .workflow.guard, sequence: .workflow.sequence, verify: .workflow.state.progress["task:verify"] | {status, steps, checks}}' host/test-step.json
{
  "guard": {
    "kind": "review_required",
    "task": "task:review"
  },
  "sequence": 9,
  "verify": {
    "status": "satisfied",
    "steps": 2,
    "checks": {
      "behavior-tests": "attempt:wf-30a46309efc47f9b36670e5f2dc8cd381414577f5fa728e5",
      "build": "attempt:wf-3b6e7e5f2bcb602f380d1c4fa86869a1d0cb835fce5a37d1"
    }
  }
}
```

The tests passed and `task:verify` is `satisfied`. The exit status is 3 all the same. Exit 3 from a
`workflow` command means "the command worked, and the run cannot take another step now": the guard
is `review_required`, which no packet can answer.

## Step 13: see the gates hold

Nothing but a review moves the run forward now. `workflow next` has no ticket to give:

```console
$ wf next; echo "exit=$?"
{
  "error": "workflow_gate_waiting",
  "schema": "brainiac-diagnostic/v1"
}
exit=2
```

`workflow complete` computes the completion status from the evidence. With the review missing it
is `incomplete`:

```console
$ wf complete > host/complete-early.json; echo "exit=$?"
exit=3
$ jq '{schema, status, guard, coverageDiagnostic, checks: [.verification.report.checks[] | {id, required, status, reason}]}' -c host/complete-early.json
{"schema":"brainiac-completion/v1","status":"incomplete","guard":{"kind":"review_required","task":"task:review"},"coverageDiagnostic":"review_missing","checks":[{"id":"behavior-tests","required":true,"status":"passed","reason":"verified_native_check"},{"id":"benchmark","required":false,"status":"unsupported","reason":"check_adapter_not_implemented"},{"id":"build","required":true,"status":"passed","reason":"verified_native_check"},{"id":"requirement-coverage","required":true,"status":"missing","reason":"review_missing"},{"id":"review","required":true,"status":"missing","reason":"review_missing_or_blocked"}]}
```

Two required checks have passed and two are missing. `benchmark` is optional in the verification
profile and has no adapter, so it is `unsupported` and does not block.

## Step 14: the independent review

A review is a reasoning turn of its own. `workflow review-prepare` builds the request: three skill
texts and seven items that hold the full source of the candidate, the specification, the tasks and
the verified check results. It contains nothing the implementer said.

```console
$ wf review-prepare > host/review-prepare.json; echo "exit=$?"
exit=0
$ jq '{requestDigest, purpose: .request.purpose, task: .request.task, contextItems: (.request.context | length)}' host/review-prepare.json
{
  "requestDigest": "df81940fbca91d74ed1547cda2a80ff5365074fea4f983de73a54a6b22226301",
  "purpose": "review",
  "task": "task:review",
  "contextItems": 10
}
```

The reviewer's reply is a review draft: a summary, findings and open uncertainty. A draft has no
field that approves anything. The fixture draft has one finding, `F1`:

```console
$ cat bundle/supervisor/review-draft.json
{
  "schema": "brainiac-reasoning/v1",
  "body": {
    "review_draft": {
      "summary": "Inspect the exact candidate and supplied test evidence.",
      "findings": [
        {
          "id": "F1",
          "path": "parser/src/lib.rs",
          "line": 1,
          "description": "Confirm caller-selected bounds are enforced before returning a value.",
          "recommendation": "Verify the bound check and the matching acceptance test."
        }
      ],
      "uncertainty": []
    }
  }
}
```

The review input wraps that draft in a one-step script bound to the review request:

```bash
jq -n --slurpfile prepare host/review-prepare.json --slurpfile draft bundle/supervisor/review-draft.json '{
  script: ({apiVersion: "brainiac-script/v1", name: "independent-review",
            steps: [{request: $prepare[0].requestDigest, output: ($draft[0] | tojson)}]} | tojson),
  timeout_ms: 1000}' > host/review-input.json
```

A review also needs a **review grant**: the host's statement that the reviewer session is not the
implementer session, bound to this exact request. The fixture grant names a request of all zeros
and has expired, so it is refused:

```console
$ wf review --file host/review-input.json --grant bundle/supervisor/review-grant.json; echo "exit=$?"
{
  "error": "review_authority_mismatch",
  "schema": "brainiac-diagnostic/v1"
}
exit=2
```

Write the request digest and a later expiry into a copy:

```console
$ jq --arg r "$(jq -r .requestDigest host/review-prepare.json)" '.request = $r | .expires_ms = 4102444800000' bundle/supervisor/review-grant.json > host/review-grant.json
$ cat host/review-grant.json
{
  "issuer": "operator",
  "reviewer_session": "review-session-1",
  "implementer_session": "implementation-session-1",
  "request": "df81940fbca91d74ed1547cda2a80ff5365074fea4f983de73a54a6b22226301",
  "expires_ms": 4102444800000
}
$ wf review --file host/review-input.json --grant host/review-grant.json > host/review.json; echo "exit=$?"
exit=3
$ jq '{schema, guard, sequence, lastTransition: .state.lastTransition}' host/review.json
{
  "schema": "brainiac-workflow-report/v1",
  "guard": {
    "kind": "review_blocked",
    "receipt": "7de26e23cbb5b5f3052fba8f0e0fe76e1f039951faef457b2a4b036b872973da",
    "task": "task:review"
  },
  "sequence": 12,
  "lastTransition": {
    "clear": false,
    "kind": "review_recorded",
    "receipt": "7de26e23cbb5b5f3052fba8f0e0fe76e1f039951faef457b2a4b036b872973da",
    "task": "task:review"
  }
}
```

The review is recorded. `receipt` is the digest of the stored review record. The review is not
clear (`"clear": false`), because finding `F1` is open, so the guard is `review_blocked`.

## Step 15: dispose of the finding

An open finding is closed in one of two ways. A real defect is fixed by a patch, which then needs
new checks and a new review; because no step is accepted while the guard is `review_blocked`, that
patch is sent under a revised plan (`workflow start --plan` with a plan whose `previous` is the
active one), which returns every task to `pending`. A false positive is dismissed with a written
rationale, called a **disposition**. Finding `F1` asks for confirmation of something the tests already prove, so
dismiss it.

The dispositions file names the receipt and gives one rationale per finding:

```console
$ jq -n --arg receipt "$(jq -r .guard.receipt host/review.json)" '{receipt: $receipt, dispositions: [{finding: "F1",
  rationale: "False positive: the bound check runs before any value is returned, and the passing boundaries test asserts that parse_bounded(\"10\", 9) is None."}]}' > host/dispositions.json
$ cat host/dispositions.json
{
  "receipt": "7de26e23cbb5b5f3052fba8f0e0fe76e1f039951faef457b2a4b036b872973da",
  "dispositions": [
    {
      "finding": "F1",
      "rationale": "False positive: the bound check runs before any value is returned, and the passing boundaries test asserts that parse_bounded(\"10\", 9) is None."
    }
  ]
}
```

A disposition must be authorised word for word. `workflow disposition-digest` prints the digest of
this exact file content, and the review grant must carry it:

```console
$ brainiac workflow disposition-digest --file host/dispositions.json > host/disposition-digest.json; echo "exit=$?"
exit=0
$ cat host/disposition-digest.json
{
  "digest": "db5baf059e35dafa2b7836fc614b4f6b37bcd23530292f7a8710270320f30db6",
  "schema": "brainiac-review-disposition-digest/v1"
}
```

The grant must also name the current review request. The request changed when the review was
recorded, because it includes the sequence. Prepare again and compare:

```console
$ wf review-prepare > host/review-prepare-2.json; echo "exit=$?"
exit=0
$ jq -r .requestDigest host/review-prepare.json host/review-prepare-2.json
df81940fbca91d74ed1547cda2a80ff5365074fea4f983de73a54a6b22226301
f3b26cb6fcbaf7ea84703cd99d5bc5d85dfc071391b051160c7235d025342804
```

A grant for the new request that carries no disposition digest is not enough:

```console
$ jq --arg r "$(jq -r .requestDigest host/review-prepare-2.json)" '.request = $r | .expires_ms = 4102444800000' bundle/supervisor/review-grant.json > host/review-grant-2.json
$ wf review-dispose --file host/dispositions.json --grant host/review-grant-2.json; echo "exit=$?"
{
  "error": "review_disposition_authority_required",
  "schema": "brainiac-diagnostic/v1"
}
exit=2
```

The grant with the digest works:

```console
$ jq --arg r "$(jq -r .requestDigest host/review-prepare-2.json)" --arg d "$(jq -r .digest host/disposition-digest.json)" '.request = $r | .expires_ms = 4102444800000 | .disposition = $d' bundle/supervisor/review-disposition-grant.json > host/disposition-grant.json
$ cat host/disposition-grant.json
{
  "issuer": "operator",
  "reviewer_session": "review-session-1",
  "implementer_session": "implementation-session-1",
  "request": "f3b26cb6fcbaf7ea84703cd99d5bc5d85dfc071391b051160c7235d025342804",
  "expires_ms": 4102444800000,
  "disposition": "db5baf059e35dafa2b7836fc614b4f6b37bcd23530292f7a8710270320f30db6"
}
$ wf review-dispose --file host/dispositions.json --grant host/disposition-grant.json > host/dispose.json; echo "exit=$?"
exit=0
$ jq '{schema, guard, sequence, lastTransition: .state.lastTransition, tasks: (.state.progress | map_values(.status))}' host/dispose.json
{
  "schema": "brainiac-workflow-report/v1",
  "guard": {
    "kind": "tasks_satisfied"
  },
  "sequence": 13,
  "lastTransition": {
    "clear": true,
    "kind": "review_recorded",
    "receipt": "b4e0fa4a6a1973e96598f7877bc190845af75576ab31df365204374da393cb9a",
    "task": "task:review"
  },
  "tasks": {
    "task:design": "satisfied",
    "task:implement": "satisfied",
    "task:review": "satisfied",
    "task:verify": "satisfied"
  }
}
```

A new review record, with a new receipt, replaces the blocked one. All four tasks are satisfied and
the guard is `tasks_satisfied`: the scheduler has nothing left to dispatch.

## Step 16: compute completion

`tasks_satisfied` is the scheduler's view. `workflow complete` asks the stricter question: does
recorded evidence, for the current candidate, cover every required check and every acceptance
criterion of the specification?

```console
$ wf complete > host/complete.json; echo "exit=$?"
exit=0
$ jq '{schema, status, guard, coverageDiagnostic, checksSatisfied: .verification.report.checksSatisfied, mappings: [.coverage.mappings[] | {task, check, kind, requirement, acceptance}]}' host/complete.json
{
  "schema": "brainiac-completion/v1",
  "status": "verified",
  "guard": {
    "kind": "tasks_satisfied"
  },
  "coverageDiagnostic": null,
  "checksSatisfied": true,
  "mappings": [
    {
      "task": "task:verify",
      "check": "build",
      "kind": "build",
      "requirement": null,
      "acceptance": []
    },
    {
      "task": "task:verify",
      "check": "parser-cases",
      "kind": "behavior-tests",
      "requirement": "requirement:decimal",
      "acceptance": [
        "AC-boundaries",
        "AC-caller-limit"
      ]
    },
    {
      "task": "task:review",
      "check": "review",
      "kind": "review",
      "requirement": null,
      "acceptance": []
    }
  ]
}
```

The status is `verified` and the exit status is 0. `mappings` is the requirement coverage: the test
check `parser-cases` passed and is declared to cover both acceptance criteria of
`requirement:decimal` from step 7. The engine proves the mapping and the passing result. It does not
prove that the test really exercises each criterion; that judgment stays with the reviewer.

## Step 17: export the result and apply the diff

```console
$ wf export > host/export.json; echo "exit=$?"
exit=0
$ cat host/export.json
{
  "candidate": "c3af2218e3c5c212a3c11bf4d248d3abdf5690ad1c99b8c22717515f895e9d72",
  "id": "96e28612f0eb5ab685b76124a074b4eea2481c6d19a9d0d67bbf2db011a834da",
  "path": "/tmp/demo/journal/artifacts/96e28612f0eb5ab685b76124a074b4eea2481c6d19a9d0d67bbf2db011a834da",
  "schema": "brainiac-delivery-receipt/v1",
  "status": "verified"
}
```

Export writes one file, the delivery bundle, into the journal and prints where it is. It does not
touch the project. Look inside:

```console
$ BUNDLE=$(jq -r .path host/export.json)
$ jq '{schema, status, keys: keys, changes: [.changes[] | {path, before, executable}], attempts: [.attempts[] | {action, state}], artifacts: (.artifacts | length), limitations}' "$BUNDLE"
{
  "schema": "brainiac-delivery/v1",
  "status": "verified",
  "keys": [
    "artifacts",
    "attempts",
    "changes",
    "completion",
    "diff",
    "limitations",
    "plan",
    "reviews",
    "schema",
    "snapshot",
    "specification",
    "status",
    "toolchain"
  ],
  "changes": [
    {
      "path": "parser/src/lib.rs",
      "before": "3021bf196d6c9dcc7fd62cd06fb71e6a59337a00ab8adb09649ebd60dbbe8584",
      "executable": false
    }
  ],
  "attempts": [
    {
      "action": "action:design-1",
      "state": "succeeded"
    },
    {
      "action": "action:test-1",
      "state": "succeeded"
    },
    {
      "action": "action:build-1",
      "state": "succeeded"
    },
    {
      "action": "action:implement-1",
      "state": "succeeded"
    }
  ],
  "artifacts": 16,
  "limitations": [
    "Offline scripted reasoning; model quality not established",
    "Coverage validates declared mappings and observed checks, not semantic completeness of test oracles",
    "Reviewed cooperating macOS execution only; no hostile-code isolation qualification",
    "Export does not merge, publish or deploy"
  ]
}
```

The bundle carries the completion report, the plan, the specification, the four attempts, sixteen
stored artifacts (the resolved actions, the patch, the check commands, the evidence, and the current
review record with its request) and four statements of what it does not establish. Its `diff` field
is a diff from the snapshot to the candidate:

```console
$ jq -r .diff "$BUNDLE" > host/delivery.patch
$ head -4 host/delivery.patch
diff --git "a/parser/src/lib.rs" "b/parser/src/lib.rs"
--- "a/parser/src/lib.rs"
+++ "b/parser/src/lib.rs"
@@ -1,35 +1,37 @@
$ grep -n '^[-+].*parse_bounded("\(9\|10\)", 9)' host/delivery.patch
63:+        assert_eq!(parse_bounded("9", 9), Some(9));
64:+        assert_eq!(parse_bounded("10", 9), None);
```

Each changed file is one hunk that replaces the whole file, and the file names in the header are
quoted. Apply the diff to a copy of the project, naming the file to patch, and compare the result
with the workspace:

```console
$ mkdir apply-target && cp -R project/parser project/Cargo.toml project/Cargo.lock project/rust-toolchain.toml apply-target/
$ patch apply-target/parser/src/lib.rs host/delivery.patch; echo "exit=$?"
patching file 'apply-target/parser/src/lib.rs'
exit=0
$ cmp apply-target/parser/src/lib.rs work/demo/source/parser/src/lib.rs && echo "same as the workspace candidate"
same as the workspace candidate
$ cmp project/parser/src/lib.rs "$REPO/examples/targets/rust/parser/src/lib.rs" && echo "project untouched"
project untouched
```

The patched copy equals the verified candidate, and `project/` is byte for byte what you started
with. Putting the change into the real project is your decision and your action.

The engine's own test applies the diff of its run with `git apply`. That command was not run for
this guide.

## Step 18: read the journal and clean up

`journal recover` opens the journal and lists every attempt it holds. It is also what settles
interrupted attempts after a crash; here there is nothing to settle.

```console
$ brainiac journal recover --root journal | jq '{schema, generation, attempts: [.attempts[] | {action, state}]}' -c
{"schema":"brainiac-journal/v1","generation":23,"attempts":[{"action":"action:design-1","state":"succeeded"},{"action":"action:test-1","state":"succeeded"},{"action":"action:build-1","state":"succeeded"},{"action":"action:implement-1","state":"succeeded"}]}
$ wf status | jq -c '{sequence, guard}'
{"sequence":13,"guard":{"kind":"tasks_satisfied"}}
```

`generation` counts how many times a process has opened this journal. `workspace cleanup` removes
the workspace's `source`, `build` and `scratch` directories. The journal and the store stay, and so
does the delivery bundle:

```console
$ brainiac workspace cleanup --root work --run demo | jq -c '{schema, run, state}'
{"schema":"brainiac-workspace/v1","run":"demo","state":"cleaned"}
$ wf status; echo "exit=$?"
{
  "error": "workspace_not_ready",
  "schema": "brainiac-diagnostic/v1"
}
exit=2
$ ls "$BUNDLE" > /dev/null && echo "delivery bundle kept"
delivery bundle kept
```

The loop is closed: a request became a specification, a plan, a design note, a patch, two passing
checks, a review and an exported, verified result, and each of those is a file you can read.

## What this guide leaves out

- **A model in the loop.** Every reply here came from a script. The CLI has no command that lets a
  live provider drive `workflow step`. Planned, not built: BRC-035.
- **Failure and repair.** A failing test opens the path `workflow diagnose` and `workflow repair`,
  and a rejected action opens `workflow retry`. [Supervision and
  completion](../engine/supervision-and-completion.md) shows both with real output.
- **Cancellation and crash recovery.** The same document describes them. They were not run from the
  command line for this guide. The tests in `tests/m2_loop.rs` and
  `tests/support/supervisor_crash.rs` exercise them.
- **C++.** The same loop runs on the C++ fixture `examples/targets/cpp` with the CMake and CTest
  adapter. The test `complete_offline_loops_export_apply_and_block_stale_or_missing_evidence` in
  `tests/m2_loop.rs` runs it for both languages. This guide did not walk through the C++ variant.
- **Other platforms.** The check steps need macOS. On an Intel Mac the linker variable in
  `host/make-toolchain.sh` has another name; that variant was not run.

## What can go wrong

A refusal prints `{"error": CODE, "schema": "brainiac-diagnostic/v1"}` on standard error and exits
with status 2. Nothing was changed, so fix the cause and run the command again.

| Code or symptom | Where | Cause | What to do |
|---|---|---|---|
| `expected_git_worktree_root` | Step 2 | The project is not the root of a Git work tree. | Use a Git repository, or create the layout as in step 2. |
| `governance_not_configured` | Steps 13, 16, 17 | The Blueprint in the snapshot names no verification profile. | Redo step 4, then capture a new snapshot and start a new run. |
| `reasoning_request_mismatch` | Steps 7, 8, 10 | The script is bound to another request digest. | Write the `requestDigest` printed by the matching `prepare` or `next` command into the script. |
| `review_draft_required` | Step 14 | The review script is bound to another request digest, or its reply is not a review draft. The turn is spent and `task:review` is failed with class `reasoning`. | Run `wf retry` for `task:review` with failure `reasoning`, then `review-prepare` again, and rebuild the input and the grant. |
| `plan_budget_exceeded` | Step 8 | The task budgets add up to more than the run limit. | Keep attempts × seconds, summed over the tasks, within the Blueprint's `wallTimeSeconds`. |
| `workflow_not_started` | Step 9 on | No plan is active for the run. | Run `workflow start`. |
| `invalid_arguments` | Any step | An option is missing or misspelled. In `zsh`, an unquoted variable that holds several options is passed as one word. | Use the `wf` function from step 9. |
| `untrusted_workflow_input` | Steps 10 to 15 | A packet, grant or decision file lies inside `work/`, `project/` or `journal/`. | Keep those files in `host/`. |
| `operator_action_mismatch` | Steps 10 to 12 | The grant's `action_digest` is not the digest of the packet's action. | Run `host/grant.sh` on the action file that is in the packet. |
| `command_review_required` | Step 12 | The grant for a check has `reviewed_command: false`. | Read the command in the plan, then grant with `true`. |
| `workflow_packet_mismatch` | Steps 10 to 12 | The packet names an old sequence, another task or another candidate. | Build the packet again from a fresh `workflow next` or `workflow status`. |
| `workflow_action_already_used` | Steps 10 to 12 | The action id was used before in this run. | Pick a new id, for example `action:build-2`. |
| `workflow_gate_waiting` | Steps 10 to 14 | The guard is not `ready`. | Read `wf status` and do what the guard asks. |
| `workflow_budget_exceeded`, guard `budget_exhausted` | Steps 10 to 14 | The task's or the run's time is used up. | Start again from step 4 with larger limits. A run has no pause. |
| A step exits 3 with guard `retry_required` | Steps 10 to 12 | The action was rejected or the check failed. `failure` says which. | Follow "Retry" or "Repair" in the supervision document. |
| `review_authority_mismatch` | Steps 14, 15 | The review grant names another request digest or has expired. | Run `review-prepare` again and write its digest into the grant. |
| `review_disposition_authority_required` | Step 15 | The grant has no `disposition`, or the dispositions file changed after the digest was taken. | Compute the digest again and put it in the grant. |
| `patch` asks "File to patch:" | Step 17 | `patch -p1 < host/delivery.patch` does not resolve the quoted file names in the header. | Name the file, as in step 17. |
| `workspace_not_ready` | Step 18 on | The workspace was cleaned. | Nothing; the run is over. A new run needs a new workspace. |

**Read next:** [supervision and completion](../engine/supervision-and-completion.md) for every state
and refusal of the workflow, [planning](../engine/planning.md) for the specification and the task
plan, and [authority and policy](../engine/authority-and-policy.md) for how a grant is evaluated.
