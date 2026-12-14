# Examples

**Who this is for:** someone who wants to try a `brainiac` command with input that is known to
work, or who needs a model for an input file of their own.

This folder holds the input files of the engine's commands. This page says what each folder
contains and which command reads it, then walks through three commands you can run from the
repository root right now. Eight folders have a page of their own with a longer walk-through.

## Terms

| Term | Meaning |
|---|---|
| Fixture | An input file kept in the repository so that a command, a test or a document has something known to work on. |
| Bundle | A directory of configuration that a command reads as a unit: a Blueprint and the files it names. `examples/` itself is a bundle. |
| Blueprint | A JSON document (`apiVersion: brainiac/v1`, `kind: ProjectBlueprint`) that states what a project is and what a run on it may request. |
| Digest | The SHA-256 of some bytes, written as 64 hexadecimal characters. The engine identifies files and requests by digest. |
| Placeholder digest | A digest of 64 zeros (or one repeated letter) in a fixture. It marks a value that belongs to your run and that you must replace. |

## Why the files are here, and one rule

The engine's tests read files from this folder, so they are accepted by the code as it is today.
The documents use the same files, so what you read is what the tests check.

The rule: **copy a fixture before you change it.** Several fixtures are bound to each other by
digest (a plan names the digest of its workflow; a script names the digest of the request it
answers). An edit in place breaks the tests. A run of your own also needs its own values where a
fixture has a placeholder digest, and the operator's files must live outside the target repository
and the workspace anyway.

## What is in each folder

| Folder | What it holds | Commands that read it | Page |
|---|---|---|---|
| `blueprints/` | Six Blueprints: a C++ and a Rust feature, the same two with the five native skills (`*-native-planning`), one with a verification profile (`rust-governed-feature`), one with an empty skill catalog (`rust-specification`). | `blueprint validate`, `blueprint check`, `snapshot capture` | this page |
| `workflows/`, `plans/` | The feature workflow the Blueprints name, and a plan that maps each of its steps to a requirement. | `blueprint check`, `snapshot capture` | this page |
| `policies/` | A snapshot policy: which paths of the target repository go into a snapshot. | `snapshot capture`, `snapshot verify` | [snapshots](../docs/engine/snapshots-workspaces-evidence.md) |
| `protocol/` | One message in the engine's typed protocol. | `protocol check` | this page |
| `control/` | A policy request with its context, and evidence metadata with its binding. | `policy check`, `evidence record`, `evidence verify` | [authority](../docs/engine/authority-and-policy.md) |
| `checks/` | Options for a build or test check: three for CMake (configure, build, test), two for Cargo. | `check plan`, `check run` | [actions and checks](../docs/engine/actions-and-checks.md) |
| `targets/cpp/`, `targets/rust/` | Two small projects with the same feature, a bounded decimal parser. They stand in for a target repository. | `inspect`, `snapshot capture` | [run the offline loop](../docs/guides/run-the-offline-loop.md) |
| `reasoning/` | Scripts for the scripted reasoning backend: seven cases, valid and invalid. | `script check`, `script request-digest`, `script replay` | [reasoning](reasoning/README.md) |
| `specifications/` | Operator input and scripted replies for a feature specification. | `spec prepare`, `spec plan` | [specifications](specifications/README.md) |
| `task-plans/` | Operator input and a scripted reply for a task plan. | `plan prepare`, `plan generate` | [task plans](task-plans/README.md) |
| `supervisor/` | A workflow packet and the operator's decision files: retry, repair, cancel, review. | `workflow step` and the other `workflow` commands | [supervisor](supervisor/README.md) |
| `context/` | A request to select source files for a model to read. | `context select` | [context](context/README.md) |
| `governance/` | A verification profile, three skill catalogs and two request files. | `snapshot capture`, `skill select`, `verify evaluate` | [governance](governance/README.md) |
| `providers/` | A normalized provider stream, routes, a budget, an egress policy and two host templates. | the `provider` commands | [providers](providers/README.md) |
| `providers/wire/` | Eight authored streams in the providers' own wire format. | `provider wire-replay` | [wire](providers/wire/README.md) |
| `skills/review/` | One small skill package for the loader's tests. | `skill check`, `skill select` | [governance](governance/README.md) |
| `skills/native/` | The five skill packages that ship with the engine: `decomposition`, `cpp`, `rust`, `test-design`, `review`. | `skill check`, `skill select`, the planners | [skills and agents](../docs/engine/skills-and-agents.md) |
| `host_probe/`, `storage_probe.rs` | Two Rust programs, not input files: the process and sandbox experiment, and the storage crash experiment that `make check` runs. | `cargo run --locked --offline --example storage_probe` | [engineering standards](../docs/engine/engineering-standards.md) |

## Try it: three commands

Run these from the repository root. They read files and write nothing.

**1. Check that a Blueprint is well formed.** `blueprint validate` checks one file by itself: a
known version, known fields, valid values. It prints the digest that identifies the Blueprint:

```console
$ brainiac blueprint validate --file examples/blueprints/rust-feature.json
{
  "digestScheme": "brainiac-blueprint-sha256/v1",
  "name": "rust-feature",
  "schema": "brainiac-blueprint-check/v1",
  "sha256": "4eb776d07da8f9e802d0c3b5b2f7173eb417ed744afe6d30816b9f70b63f59ad",
  "stage": "structural"
}
```

`"stage": "structural"` is the engine telling you what it did not check: whether the files the
Blueprint names exist and fit together.

**2. Check the Blueprint together with its workflow and plan.** `blueprint check` takes a bundle
directory and paths inside it. It resolves the references, checks every step against the engine's
built-in action contracts, and prints the order in which the steps can run:

```console
$ brainiac blueprint check --bundle examples --file blueprints/rust-feature.json --plan plans/feature.json
{
  "blueprintSha256": "4eb776d07da8f9e802d0c3b5b2f7173eb417ed744afe6d30816b9f70b63f59ad",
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

The three digests identify exactly what was checked. A snapshot records the same values, so a run
cannot later claim a different workflow.

**3. Check a protocol message.** `protocol check` reads one message from standard input and prints
it back in compact form when it is valid. The message here is a proposal to inspect one file:

```console
$ brainiac protocol check < examples/protocol/inspect.json
{"schema":"brainiac-protocol/v1","body":{"request":{"id":"action:inspect","task":"task:1","run":"run:1","snapshot":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","operation":{"inspect/v1":{"paths":["src/lib.rs"]}},"effects":["read_source"]}}}
```

A valid proposal is still only a proposal. Whether it may run is a separate decision; see
[authority and policy](../docs/engine/authority-and-policy.md).

## What the placeholder values mean

| You see | It means |
|---|---|
| `"snapshot": "aaaa…"`, `"candidate": "0000…"` | The digest of your run's source. Take it from `snapshot capture` or `candidate inspect`. |
| `"configuration": "bbbb…"` or `"1111…"` | The digest of your run's configuration. `snapshot capture` prints it as `configurationSha256`. |
| `"request": "0000…"` in a script | The digest of the request the script answers. A `prepare` command prints it as `requestDigest`. |
| `"run": "run:feature"`, `"run:fixture"` | Your run's name, with the prefix `run:`. |
| `"expires_ms": 0`, `"expiresMs": 0` | An expiry time that has already passed. Set a real time in milliseconds since 1970. |

A fixture with a placeholder is refused when you use it unchanged. That is deliberate: a real run
must not be able to succeed with made-up identities.

## What can go wrong

**A referenced file is missing.** The plan path does not exist in the bundle:

```console
$ brainiac blueprint check --bundle examples --file blueprints/rust-feature.json --plan plans/nope.json
{
  "error": "unreadable_reference",
  "location": "plans/nope.json",
  "schema": "brainiac-diagnostic/v1"
}
$ echo $?
2
```

`location` names the reference that failed. Paths after `--file` and `--plan` are relative to the
bundle directory, not to the current directory.

Other refusals you may meet with these files:

| Code | Cause | What to do |
|---|---|---|
| `unsupported_version` | A Blueprint's `apiVersion` is not `brainiac/v1`. | Use the supported version. |
| `invalid_arguments` | A flag is missing, repeated or unknown. | Compare with `brainiac --help`. |
| `expected_git_worktree_root` | `inspect` or `snapshot capture` was pointed at `examples/targets/rust` inside this repository. The engine wants the top of a Git working tree. | Copy the target folder somewhere else and make the copy its own repository. |
| `operator_action_mismatch`, `reasoning_request_mismatch`, `context_scope_mismatch` | A fixture with a placeholder digest was used unchanged. | Replace the placeholder with your run's value; the folder's page shows how. |

**Read next:** [reasoning](reasoning/README.md) for the scripted backend that the later folders
build on, and [run the offline loop](../docs/guides/run-the-offline-loop.md) for all the folders
used together in one run.
