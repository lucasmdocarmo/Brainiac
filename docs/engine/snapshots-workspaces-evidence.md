# Snapshots, workspaces and evidence

**Who this is for:** An engineer who runs the Brainiac engine by hand or changes its storage code
and needs to know what the engine keeps on disk, why, and which command produces each piece.

This document covers the engine's state: the project inventory, the frozen inputs of a run (the
snapshot), the per-run working copy (the workspace), the store of results (evidence) and the record
of what was attempted (the journal). After reading it you can take a project from `brainiac inspect`
to a verified evidence record and back to a cleaned workspace, and read every refusal on the way.

## The problem

A run changes code and then claims the change is good. Three things can make that claim worthless:

- The run edits the user's own checkout and damages work in progress.
- The files change between "the tests passed" and "here is the result", so the result describes
  code that no longer exists.
- The process dies half-way and the next process repeats or skips a step without knowing.

The engine answers each one with a mechanism. It never writes to the project: it works in a copy.
It names every input by a hash of its bytes, so a result says exactly what it was measured on. It
writes its intention to a journal before acting and the outcome after, so a restart knows what is
uncertain.

## Terms

| Term | Meaning |
|---|---|
| Project | The repository the run is about. The engine only reads it. It must be the root of a Git working tree. |
| Digest, id | A SHA-256 hash written as 64 lowercase hexadecimal characters. Every stored object is named by the digest of its bytes. |
| Blueprint | The project's manifest for the engine: a JSON file with `apiVersion: brainiac/v1` and `kind: ProjectBlueprint`. |
| Bundle | An operator-owned directory, outside the project, that holds the Blueprint and the files it refers to. |
| Snapshot policy | A JSON file in the bundle that says which project paths a snapshot includes and excludes. |
| Snapshot | One archive file that holds the selected project files and the bundle's configuration files as they were at capture. Its id is the digest of the whole archive. |
| Configuration digest | The digest of the list of configuration files in a snapshot (`configurationSha256`). Later records carry it as `configuration`. |
| Store | A directory of read-only files, each named by its digest. Nothing in a store is ever replaced. |
| Workspace root | An operator-owned directory that holds one directory per run. |
| Run | One execution of a task. Its name, for example `demo-1`, is also its directory name in the workspace root. In action records it appears as `run:demo-1`. |
| Workspace | The run's directory: a copy of the snapshot's source files plus empty `build` and `scratch` directories. |
| Lease | The exclusive lock a process holds on a workspace while it uses it. |
| Candidate | The current content of a workspace's `source` directory. Its digest is printed by `brainiac candidate inspect`. |
| Evidence | A stored result: a payload (for example test output) and a manifest that says what produced it and what it was measured on. |
| Binding | Three digests in an evidence manifest: `candidate`, `configuration` and `tool`. |
| Journal | A directory with a SQLite database that records every action attempt and its state. |
| Attempt | One try at executing one action. Its id has the prefix `attempt:`. |

## The directories of a run

The operator creates these directories and keeps them apart. The engine refuses a snapshot store
inside the project or the bundle, a workspace root that overlaps the project or the snapshot store,
and a journal that overlaps the workspace root or the project.

| Directory | Flag | Holds | Written by |
|---|---|---|---|
| Project | `--project` | The repository. | Never by the engine. |
| Bundle | `--bundle` | Blueprint, workflow, plan, snapshot policy. | The operator. |
| Snapshot store | `--store` | Snapshot archives. | `snapshot capture`. |
| Workspace root | `--root` | One directory per run. | `workspace create`, patches, build tools. |
| Evidence store | `--store` | Evidence payloads and manifests. | `evidence record`, `policy check --store`. |
| Journal | `--journal`, or `--root` for `journal recover` | `state.db`, `owner.lock`, `artifacts/`. | Every command that executes an action. |

## The worked example

The steps below use a small project. Create it and the state directories:

```bash
mkdir -p /tmp/demo/project/src /tmp/demo/store /tmp/demo/work /tmp/demo/evidence \
         /tmp/demo/journal /tmp/demo/inputs
git init -q /tmp/demo/project
printf '[package]\nname = "demo"\nversion = "0.1.0"\nedition = "2021"\n' > /tmp/demo/project/Cargo.toml
printf 'pub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n' > /tmp/demo/project/src/lib.rs
printf 'API_TOKEN=not-a-real-token\n' > /tmp/demo/project/.env
printf 'notes\n' > /tmp/demo/project/NOTES.md
```

Nothing is committed. Run the `brainiac` commands from the Brainiac repository root, because they
use its `examples` directory as the bundle. On macOS the engine prints the resolved form of
`/tmp/demo`; the outputs below show it as `/tmp/demo`.

## Step 1: inspect the project

`brainiac inspect` reads a project and prints an inventory: the Git revision, whether the working
tree is clean, and which build, toolchain, test, CI and infrastructure files it found. It looks for
a fixed list of 23 markers such as `Cargo.toml`, `CMakeLists.txt`, `tests` and `.github/workflows`.
It runs nothing and writes nothing, not even Git's index.

```console
$ brainiac inspect --project /tmp/demo/project
{
  "dirty_tree_policy": "observe-only",
  "observations": [
    {
      "category": "build",
      "facts": {
        "candidate_build": "cargo build",
        "candidate_tests": "cargo test",
        "edition": "2021"
      },
      "path": "Cargo.toml",
      "state": "present"
    },
    {
      "category": "build",
      "detail": "marker missing",
      "path": "Cargo.lock",
      "state": "absent"
    },
    …
  ],
  "revision": null,
  "root": "/tmp/demo/project",
  "schema": "brainiac-inventory/v1",
  "working_tree": "dirty"
}
```

| Field | Values |
|---|---|
| `revision` | The commit id of `HEAD`, or `null` when nothing is committed yet. |
| `working_tree` | `clean`, `dirty` (staged, unstaged or untracked changes) or `unknown` (the engine could not prove it clean, for example with submodules). |
| `observations[].state` | `present`, `absent`, `unsupported` (found but not usable: a link, an unparseable file, a build system without an adapter) or `unreadable`. |
| `candidate_build`, `candidate_tests` | Suggestions derived from the marker. They are not executed. |

The path must be the exact root of the working tree. The engine does not search parent directories,
so it cannot pick up a repository the operator did not mean. A subdirectory is refused:

```console
$ brainiac inspect --project /tmp/demo/project/src
{
  "error": "expected_git_worktree_root"
}
```

With `--require-clean` a tree that is not `clean` is refused with `clean_tree_required`. The home
directory and `/` are refused with `unsafe_project_root`.

## Step 2: validate the Blueprint and check the bundle

A snapshot freezes configuration as well as source. Two commands test the configuration first.

`brainiac blueprint validate --file PATH` checks one Blueprint file by itself: the JSON shape, no
unknown or repeated field, at most 65,536 bytes and 32 levels of nesting. It prints the digest of
the Blueprint's canonical form (keys sorted), so two files that differ only in key order or spacing
have the same digest.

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

`brainiac blueprint check --bundle DIR --file REL [--plan REL]` goes further. It opens the Blueprint
inside the bundle, follows its `workflow.definition` reference, reads the plan, and checks that they
agree: the workflow has the id and version the Blueprint names, its steps form a graph without
cycles, and the plan's `workflowSha256` is the digest of that workflow. Paths are relative to the
bundle and cannot leave it. These are exactly the files a snapshot freezes.

```console
$ brainiac blueprint check --bundle examples --file blueprints/rust-feature.json \
    --plan plans/feature.json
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

The workflow and plan formats are described in [Planning](planning.md).

## Step 3: capture a snapshot

`brainiac snapshot capture` writes one archive into the snapshot store and prints a receipt.

```console
$ brainiac snapshot capture --project /tmp/demo/project --bundle examples \
    --file blueprints/rust-feature.json --plan plans/feature.json \
    --policy policies/source.json --store /tmp/demo/store
{
  "configurationFiles": 4,
  "configurationSha256": "e8ad8bfef55ce72dd5e1d7e54769bbad1f1df2677f38be8fcee743ba7d825702",
  "exclusions": [
    {
      "path": ".env",
      "reason": "sensitive_path"
    },
    {
      "path": "NOTES.md",
      "reason": "outside_selection"
    }
  ],
  "id": "c494d45cd81b8d9c246c4b803a22129f92184b1d8d1ee5a3d2b8cc1942e0b47c",
  "schema": "brainiac-snapshot-receipt/v1",
  "sourceFiles": 2,
  "sourceSha256": "d01e952c487b1e15821861f81ed8305f4412dd5a58c383a4e4154cb0e4fcdb01"
}
```

The store now has one file, named by `id`, with mode `0400`. The two source files are `Cargo.toml`
and `src/lib.rs`. The four configuration files are the Blueprint, its workflow, the plan and the
snapshot policy. A Blueprint with a `governance` section adds the files it names.

**Which project files are taken.** The engine lists every path in Git's index plus every untracked
path. Uncommitted and untracked content is captured as it is on disk: the snapshot is of the working
tree, not of a commit. Each path is then tested in this order, and the first match excludes it:

| Reason | Rule |
|---|---|
| `sensitive_path` | A path part is a known secret location or name: `.ssh`, `.aws`, `.azure`, `.gnupg`, `.kube`, `.docker`, `.netrc`, `_netrc`, `.npmrc`, `.pypirc`, `.git-credentials`, `id_rsa`, `id_ed25519`, `id_ecdsa`, `secrets`, `credentials`; or starts with `.env`, `credentials.`, `secret.`, `secrets.`; or ends with `.pem`, `.key`, `.p12`, `.pfx`, `.jks`, `.kdbx`, `.tfstate`, `.tfvars`. |
| `git_ignored` | Git's ignore rules match the path. |
| `policy_excluded` | The path is under an entry of the snapshot policy's `exclude` list. |
| `outside_selection` | The path is under no entry of the policy's `include` list. |
| `absent_from_worktree` | The index lists the file but it is not on disk. |
| `credential_signature` | The file's content has a private-key header, an AWS access key id (`AKIA` or `ASIA` followed by 16 upper-case letters or digits), or a token that starts with `ghp_`, `github_pat_`, `sk-ant-` or `sk-proj-` and has at least 16 more characters. |

The snapshot policy used here is
[`examples/policies/source.json`](../../examples/policies/source.json): `apiVersion`
`brainiac-snapshot-policy/v1`, a non-empty `include` list and an `exclude` list. Entries are path
prefixes by whole path parts: `src` matches `src/lib.rs`, not `src-old/lib.rs`.

A symbolic link, a FIFO or a file with more than one hard link in the selection stops the capture
(`unsupported_source_entry`, `hardlinked_source`). The engine does not guess what such an entry
should become. A configuration file that looks sensitive also stops it (`sensitive_configuration`).

**Dirty trees.** The Blueprint's `project.dirtyTreePolicy` decides. `snapshot-with-exclusions`
captures the tree as it is. `clean-only` refuses a tree that is not `clean` with
`clean_tree_required`.

**The archive format.** The file is the text line `brainiac-snapshot/v1`, an 8-byte big-endian
length, a JSON manifest (`brainiac-snapshot-manifest/v1`) and then the bytes of every file in
manifest order. The manifest holds the project's absolute path, the revision, the tree state, the
bundle-relative paths of Blueprint, plan and policy, the `blueprint check` report, one entry per
file (`path`, `size`, `sha256`, `executable`, and `indexOid` for tracked files) and the exclusions.
Because `id` is the digest of all of it, the id changes when any selected byte changes, when the
project moves to another path, and when a new excluded file appears.

Capture reads the inputs twice and compares the results. If they differ it fails with
`inputs_changed_during_capture` and stores nothing. Capturing unchanged inputs again returns the
same receipt and keeps the existing file.

## Step 4: verify a snapshot

`brainiac snapshot verify` takes the same flags plus `--id`. It does two things: it hashes the
stored archive and compares the result with the id, and it collects the inputs again and compares
their id with the given one. On success it prints the same receipt as capture.

```console
$ brainiac snapshot verify --project /tmp/demo/project --bundle examples \
    --file blueprints/rust-feature.json --plan plans/feature.json \
    --policy policies/source.json --store /tmp/demo/store \
    --id c494d45cd81b8d9c246c4b803a22129f92184b1d8d1ee5a3d2b8cc1942e0b47c
{
  "configurationFiles": 4,
  "configurationSha256": "e8ad8bfef55ce72dd5e1d7e54769bbad1f1df2677f38be8fcee743ba7d825702",
  …
  "id": "c494d45cd81b8d9c246c4b803a22129f92184b1d8d1ee5a3d2b8cc1942e0b47c",
  "schema": "brainiac-snapshot-receipt/v1",
  "sourceFiles": 2,
  "sourceSha256": "d01e952c487b1e15821861f81ed8305f4412dd5a58c383a4e4154cb0e4fcdb01"
}
```

Use it to answer "is this snapshot still what the project and bundle look like?" before starting
work on it. The last section of the example shows it failing.

## Step 5: create a workspace

`brainiac workspace create` builds the run's directory from the archive. It does not read the
project, so the project may change or disappear afterwards.

```console
$ brainiac workspace create --root /tmp/demo/work --run demo-1 --store /tmp/demo/store \
    --snapshot c494d45cd81b8d9c246c4b803a22129f92184b1d8d1ee5a3d2b8cc1942e0b47c
{
  "configuration": "e8ad8bfef55ce72dd5e1d7e54769bbad1f1df2677f38be8fcee743ba7d825702",
  "device": 16777232,
  "inode": 129757775,
  "project": "/tmp/demo/project",
  "run": "demo-1",
  "schema": "brainiac-workspace/v1",
  "snapshot": "c494d45cd81b8d9c246c4b803a22129f92184b1d8d1ee5a3d2b8cc1942e0b47c",
  "state": "ready"
}
```

The result on disk:

```text
/tmp/demo/work/.manager-lock          lock that serializes create, claim and cleanup in this root
/tmp/demo/work/demo-1/owner.json      the record printed above
/tmp/demo/work/demo-1/lease           the lease lock file (empty)
/tmp/demo/work/demo-1/source/         Cargo.toml, src/lib.rs: the files patches change
/tmp/demo/work/demo-1/build/          empty: build tools write here
/tmp/demo/work/demo-1/scratch/        empty: temporary files
```

Why three directories: a patch may change `source`, a build tool may read `source` and write only
`build` and `scratch`. Keeping them apart lets a grant allow one without the other
(see [Authority and policy](authority-and-policy.md)). Configuration files are not copied into the
workspace. Later commands read them from the archive, so nothing a build tool writes can change the
run's rules.

The record's `state` is `creating` while files are written, `ready` afterwards and `cleaned` after
cleanup. `device` and `inode` identify the run directory itself; a directory that was moved or
replaced no longer matches its record and is refused with `unowned_workspace`. A run name is 1 to 64
characters from letters, digits, `_` and `-`.

Before it writes, the engine checks every archive entry again: each path must be a safe relative
path of at most 32 parts and each file's bytes must match its recorded digest. A crafted archive
with a path such as `../../escape` is refused with `unsafe_snapshot_entry` and nothing is created.

**The lease.** Every command that uses a workspace first claims it: it takes an exclusive,
non-blocking lock on the `lease` file and keeps it until the process ends. A second process gets
`workspace_busy` at once. The operating system drops the lock when its holder exits, so a crashed
process leaves no stale lease behind. While another process held the lease of a run `demo-2`:

```console
$ brainiac workspace cleanup --root /tmp/demo/work --run demo-2
{
  "error": "workspace_busy",
  "schema": "brainiac-diagnostic/v1"
}
```

`brainiac candidate inspect` claims the lease, hashes the `source` directory and prints the
candidate digest. It is the identity evidence is bound to.

```console
$ brainiac candidate inspect --root /tmp/demo/work --run demo-1
{
  "candidate": "fdb253c4d2468356a80f7cc883b602ddbe85d3c1a566a32348802ffd327b8bdc",
  "configuration": "e8ad8bfef55ce72dd5e1d7e54769bbad1f1df2677f38be8fcee743ba7d825702",
  "files": {
    "Cargo.toml": {
      "executable": false,
      "sha256": "df215b5d914143d5c7548e81d6cad86f8ba293eb684ba775c08e99d5398d9e1a"
    },
    "src/lib.rs": {
      "executable": false,
      "sha256": "821d282d75c051d9a2a445ad8ef1551004aba5b3322d7a354c8a2abcd15af1e6"
    }
  },
  "patchTool": "116892114efc856e0a307ea6df10a84a88718ce717a7193641662056e3b3a255",
  "schema": "brainiac-candidate/v1"
}
```

## Step 6: record and verify evidence

An evidence record answers "what was observed, by what, on exactly which inputs". In a normal run
the executor writes evidence itself, into the journal's `artifacts` directory. The two `evidence`
commands do the same by hand against any store.

`brainiac evidence record` reads a payload from standard input and a metadata file:

```json
{
  "binding": {
    "candidate": "fdb253c4d2468356a80f7cc883b602ddbe85d3c1a566a32348802ffd327b8bdc",
    "configuration": "e8ad8bfef55ce72dd5e1d7e54769bbad1f1df2677f38be8fcee743ba7d825702",
    "tool": "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"
  },
  "attempt": "attempt:demo-1",
  "producer": "cargo",
  "kind": "check",
  "result": "passed"
}
```

| Field | Rule |
|---|---|
| `binding.candidate`, `binding.configuration` | Here: the two digests `candidate inspect` printed. |
| `binding.tool` | The digest of the tool that produced the payload. The value here is a placeholder. The executor uses the executable's digest for a command, the toolchain digest for a check and the `patchTool` digest for a patch. |
| `attempt` | `attempt:` plus 1 to 64 letters, digits, `_` or `-`. |
| `producer` | 1 to 128 letters, digits, `-`, `_` or `.`. |
| `kind` | `check`, `policy_decision`, `action_result` or `reconciliation`. |
| `result` | `passed`, `failed`, `unsupported` or `inconclusive`. |

With that file saved as `/tmp/demo/inputs/metadata.json` and a one-line test result as the payload:

```console
$ brainiac evidence record --store /tmp/demo/evidence --metadata /tmp/demo/inputs/metadata.json \
    < /tmp/demo/inputs/check-output.txt
{
  "id": "613732561f696e4ecd5cd182646c051fc508b69ce873a73be5692a509627a0f3",
  "schema": "brainiac-evidence-receipt/v1"
}
```

The store now holds two read-only files: the payload, and a manifest (`brainiac-evidence/v1`) that
names the payload by digest. The `id` is the manifest's digest. Recording the same payload with the
same metadata again returns the same id and writes nothing new.

`brainiac evidence verify` reads a manifest by id and checks four things: the manifest's bytes still
hash to the id, its binding equals the binding file given, the payload exists and hashes to its
name, and the payload has the recorded length. `/tmp/demo/inputs/binding.json` holds the three
`binding` digests from the metadata.

```console
$ brainiac evidence verify --store /tmp/demo/evidence \
    --id 613732561f696e4ecd5cd182646c051fc508b69ce873a73be5692a509627a0f3 \
    --binding /tmp/demo/inputs/binding.json
{
  "manifest": {
    "attempt": "attempt:demo-1",
    "binding": {
      "candidate": "fdb253c4d2468356a80f7cc883b602ddbe85d3c1a566a32348802ffd327b8bdc",
      "configuration": "e8ad8bfef55ce72dd5e1d7e54769bbad1f1df2677f38be8fcee743ba7d825702",
      "tool": "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"
    },
    "kind": "check",
    "payload": "d3da427ea50ea7e87c761057eeb3d2aa5e4bb6668c1772b70138065fe6c34001",
    "producer": "cargo",
    "redacted": false,
    "result": "passed",
    "retained_bytes": 36,
    "schema": "brainiac-evidence/v1",
    "truncated": false
  },
  "usableAsPass": true
}
```

`usableAsPass` is true only when `kind` is `check`, `result` is `passed`, and the payload was
neither redacted nor truncated. It is the engine's test for "this record may count as a passed
check".

Asking for the same record with a different binding is refused. This is what makes evidence stale
when the source, the configuration or the tool changes:

```console
$ brainiac evidence verify --store /tmp/demo/evidence \
    --id 613732561f696e4ecd5cd182646c051fc508b69ce873a73be5692a509627a0f3 \
    --binding examples/control/binding.json
{
  "error": "evidence_binding_mismatch",
  "schema": "brainiac-diagnostic/v1"
}
```

**Redaction.** The payload limit is 1 MiB (1,048,576 bytes). A longer payload is `truncated`. A
payload that is truncated, has a credential signature (the list in step 3) or contains one of the
strings in `--redactions FILE` (a JSON array of literal strings) is not stored. The store receives
the line `[evidence withheld by data policy]` instead, and the manifest says `"redacted": true`.
Recording still succeeds, but the record can never count as a pass. A payload with a token of the
form `ghp_…` verified as:

```console
$ brainiac evidence verify --store /tmp/demo/evidence \
    --id e2b99421c26b5d314974392484256958a18b18ba679cc68c786da7d3838f42f8 \
    --binding /tmp/demo/inputs/binding.json
{
  "manifest": {
    …
    "payload": "88ed5163ce16ec04b69588fda5cb8aeebb273723f8754b4818f09113c948a986",
    "producer": "cargo",
    "redacted": true,
    "result": "passed",
    "retained_bytes": 35,
    "schema": "brainiac-evidence/v1",
    "truncated": false
  },
  "usableAsPass": false
}
```

## Step 7: clean up the workspace

```console
$ brainiac workspace cleanup --root /tmp/demo/work --run demo-1
{
  "configuration": "e8ad8bfef55ce72dd5e1d7e54769bbad1f1df2677f38be8fcee743ba7d825702",
  "device": 16777232,
  "inode": 129757775,
  "project": "/tmp/demo/project",
  "run": "demo-1",
  "schema": "brainiac-workspace/v1",
  "snapshot": "c494d45cd81b8d9c246c4b803a22129f92184b1d8d1ee5a3d2b8cc1942e0b47c",
  "state": "cleaned"
}
```

Cleanup removes `source`, `build` and `scratch` and keeps `owner.json` and `lease`. It removes a
symbolic link as a link and never follows it. It stops with `workspace_cleanup_limit` beyond 32
directory levels or 100,000 entries. Running it again succeeds with the same output. The snapshot
archive and all evidence stay where they are. A cleaned run cannot be used again
(`workspace_not_ready`) and its name cannot be created again (`workspace_exists_or_unwritable`).

## A refusal: the project changed after the snapshot

Change one captured file in the project and verify again:

```console
$ printf 'pub fn add(a: i32, b: i32) -> i32 {\n    a - b\n}\n' > /tmp/demo/project/src/lib.rs
$ brainiac snapshot verify --project /tmp/demo/project --bundle examples \
    --file blueprints/rust-feature.json --plan plans/feature.json \
    --policy policies/source.json --store /tmp/demo/store \
    --id c494d45cd81b8d9c246c4b803a22129f92184b1d8d1ee5a3d2b8cc1942e0b47c
{
  "error": "snapshot_stale",
  "location": "snapshot",
  "schema": "brainiac-diagnostic/v1"
}
```

The archive is intact; the project no longer matches it. Either restore the file or capture a new
snapshot and start a new run. A changed archive gives a different code: with one byte appended to a
copy of the archive, the same command reported `archive_digest_mismatch`, and `workspace create`
from that copy reported `artifact_digest_mismatch`.

## The journal and restart recovery

A process can die between starting a patch and finishing it. The next process must not assume the
patch happened, and must not assume it did not. The journal makes that state visible.

A journal is an existing, private directory. The commands that execute actions refuse a journal
that overlaps the workspace root or the project (`overlapping_executor_state`). The engine creates
three things in it: `owner.lock`, `state.db` (SQLite in write-ahead-log mode with full synchronous
writes; the open fails with `journal_durability_unavailable` if those settings do not take effect)
and `artifacts/`, a store for the evidence of this journal's attempts.

**One owner.** Opening a journal takes an exclusive lock on `owner.lock`. A second process gets
`journal_busy`. Every successful open adds 1 to a stored number, the *generation*. A process that
somehow outlives its lock finds a newer generation in the database and its writes fail with
`stale_owner` or `stale_ticket`.

**Attempt states.**

```text
prepared ──► running ──► succeeded | failed | cancelled
   │            │
   │            └──► outcome_unknown ──► succeeded | failed | cancelled   (after reconciliation)
   └──► rejected | cancelled
```

| State | Meaning |
|---|---|
| `prepared` | The action and the policy decision that allowed it are stored. Nothing has happened yet. |
| `rejected` | The policy evaluator refused the action. The decision is stored as evidence. |
| `running` | Committed before the effect starts. |
| `succeeded`, `failed`, `cancelled` | The effect ended and matching evidence is stored. |
| `outcome_unknown` | The effect may or may not have happened. |

The order is the point: `running` is committed to disk before the first byte of the effect, and a
final state is committed only after its evidence is in the store. A final state whose evidence is
redacted, truncated, of the wrong kind or result, or made for another attempt is refused with
`invalid_completion_evidence`.

**Recovery.** Every open is a recovery: in the same transaction that raises the generation, each
attempt still in `running` becomes `outcome_unknown`. The engine never re-runs it. The tests kill a
process at each point and reopen the journal (`crash_recovery_matrix` in `src/journal.rs`):

| Process killed | State after reopening |
|---|---|
| Before the `prepared` commit | No attempt exists |
| After the `prepared` commit, or before the `running` commit | `prepared` |
| After the `running` commit, during or after the effect, or before the final commit | `outcome_unknown` |
| After the final commit | `succeeded` |

While any attempt in a journal is `running` or `outcome_unknown`, no other attempt can start
(`unreconciled_or_active_action`). An unknown attempt is settled by reconciliation: something looks
at the real world and reports what happened. For patches the engine can do that itself.
`brainiac patch reconcile --root DIR --run ID --journal DIR --attempt ID` compares the candidate
digest with the two digests stored in the patch's intent record. If the source is exactly the state
after the patch, the attempt becomes `succeeded`; if it is exactly the state before, `cancelled`;
anything else stays `outcome_unknown` with the reason `partial_or_conflicting_patch`. For other
actions, only a program that links the library can reconcile (`Journal::reconcile`).

`brainiac journal recover --root DIR` opens a journal, which performs the recovery above, and
prints every attempt. On an empty directory it creates the journal:

```console
$ brainiac journal recover --root /tmp/demo/journal
{
  "attempts": [],
  "generation": 1,
  "schema": "brainiac-journal/v1"
}
```

A second call prints `"generation": 2`. A journal that has seen one refused and one applied patch
(the example in [Authority and policy](authority-and-policy.md)) reports:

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
    {
      "action": "action:edit-1",
      "evidence": "f46d2e170d59a921dc1223018536a0d7d46d7628728da0607f9033f652a8cde5",
      "external_identity": "patch:f6d4ac76f5fdafe2a56607f9663c5291548894971e06c7d8d4b7328ff1312ee5",
      "generation": 2,
      "id": "attempt:edit-1",
      "run": "run:auth-1",
      "state": "succeeded"
    }
  ],
  "generation": 4,
  "schema": "brainiac-journal/v1"
}
```

An attempt's `generation` is the generation that last changed it. `external_identity` names the
effect outside the journal; for a patch it is the digest of the intent record in `artifacts/`.

An `outcome_unknown` attempt could not be produced for this document, because it needs a process
killed in the middle of an effect. Its shape is the same as above with `"state": "outcome_unknown"`.

The journal also stores the workflow state of a run; see
[Supervision and completion](supervision-and-completion.md). The write order the journal relies on
(commit intent, write the file under a temporary name, rename, sync the directory, commit the
result) is exercised on the local machine by `examples/storage_probe.rs`, which `make check-engine`
runs.

## Limits

| What | Limit | Code when exceeded |
|---|---|---|
| Blueprint, workflow, plan, policy, any JSON input file | 65,536 bytes, 32 nesting levels | `too_large`, `too_deep`, `configuration_read_limit`, `document_limit_or_syntax`, `input_limit` |
| Paths considered by a snapshot | 4,096 | `path_limit` |
| One source file | 8 MiB | `source_read_or_byte_limit` |
| All files in a snapshot | 32 MiB | `snapshot_byte_limit` |
| Snapshot manifest | 16 MiB | `snapshot_manifest_limit` |
| Evidence payload | 1 MiB | The record is marked `truncated` and withheld |
| Evidence manifest | 65,536 bytes | `artifact_too_large` |
| Entries removed by cleanup | 100,000, 32 levels deep | `workspace_cleanup_limit` |
| Attempts printed by `journal recover` | 1,024 | `journal_report_limit` |

## What can go wrong

Refusals go to standard error and exit with code 2. `snapshot` and `blueprint check` refusals add a
`location`. `blueprint validate` prints `error`, `line` and `column`, and exits with code 1 when the
file cannot be read (`read_failed`).

| Code | Command | Cause | What to do |
|---|---|---|---|
| `expected_git_worktree_root` | `inspect`, `snapshot` | The path is not the top of a Git working tree. | Pass the repository root. |
| `unsafe_project_root` | `inspect`, `snapshot` | The path is `/` or the home directory. | Use a project directory. |
| `clean_tree_required` | `inspect --require-clean`, `snapshot capture` | The tree is not clean and a clean tree is required. | Commit or remove the changes, or use `snapshot-with-exclusions`. |
| `invalid_blueprint`, `unsupported_version`, `duplicate_adapter_id` | `blueprint validate` | The Blueprint is malformed. | Fix the field at `line` and `column`. |
| `unreadable_bundle`, `unreadable_reference`, `outside_bundle` | `blueprint check`, `snapshot` | The bundle or a file in it cannot be opened, or a path leaves the bundle. | Use paths relative to the bundle. |
| `plan_workflow_mismatch` | `blueprint check`, `snapshot` | The plan's `workflowSha256` is not the workflow's digest. | Put the `workflowSha256` that `blueprint check` prints into the plan. |
| `invalid_snapshot_policy` | `snapshot` | Wrong `apiVersion`, empty `include`, or an unsafe path. | Fix the policy file. |
| `store_inside_inputs`, `bundle_overlaps_project` | `snapshot` | The store is inside the project or bundle, or bundle and project overlap. | Use separate directories. |
| `unsupported_source_entry`, `hardlinked_source` | `snapshot capture` | A selected path is a link, a special file or hard-linked. | Exclude it in the policy or replace it with a regular file. |
| `invalid_snapshot_id` | `snapshot verify` | `--id` is not 64 lowercase hexadecimal characters. | Copy the id from the receipt. |
| `unreadable_archive` | `snapshot verify` | The store has no archive with that id. | Check the store path and the id. |
| `archive_digest_mismatch` | `snapshot verify` | The archive's bytes changed. | Discard it and capture again. |
| `snapshot_stale` | `snapshot verify` | Project or bundle differ from the archive. | Capture a new snapshot. |
| `invalid_run` | `workspace` | The run name has a character outside letters, digits, `_`, `-`, or is too long. | Rename the run. |
| `artifact_unavailable`, `invalid_artifact_id`, `artifact_digest_mismatch` | `workspace create`, `evidence verify` | No object with that id, a malformed id, or changed bytes. | Check the store and the id; a changed object is lost. |
| `overlapping_workspace_boundary` | `workspace create` | The workspace root overlaps the project or the store. | Use a separate directory. |
| `workspace_exists_or_unwritable` | `workspace create` | The run name is taken or the root is not writable. | Choose a new run name. |
| `workspace_busy` | any workspace command | Another process holds the lease. | Wait for it to end. |
| `unowned_workspace` | any workspace command | No such run, or the directory does not match its record. | Check the run name. |
| `workspace_file_unavailable` | `workspace cleanup`, claims | The root has no `.manager-lock`: no workspace was ever created there. | Check `--root`. |
| `workspace_not_ready` | any command that claims | The run is `creating` or `cleaned`. | Create a new run. |
| `invalid_producer` | `evidence record` | `producer` is empty, too long or has other characters. | Use letters, digits, `-`, `_`, `.`. |
| `invalid_store` | `evidence`, `snapshot` | The store directory does not exist. | Create it first. |
| `evidence_binding_mismatch` | `evidence verify` | The record was made for other inputs. | Produce new evidence for the current inputs. |
| `journal_busy` | any journal command | Another process owns the journal. | Wait for it to end. |
| `invalid_journal_root` | any journal command | The journal directory does not exist. | Create it first. |
| `unreconciled_or_active_action` | executing commands | An attempt is `running` or `outcome_unknown`. | Reconcile it first. |
| `reconciliation_required` | `patch reconcile` | The attempt is not `outcome_unknown`. | Nothing to reconcile. |

## What is not built

- Nothing deletes from a store or a journal, and there is no retention rule. Planned, not built:
  retention and redaction tooling (BRC-063).
- One workspace has one user at a time. Planned, not built: parallel workers with separate
  workspaces (BRC-041).
- Snapshots, workspaces, evidence and the journal exist only on Unix-like systems. On another
  system `inspect` returns `unsupported_host` and the other commands are not available.
- The stores are not encrypted and not signed. Protection is the file system's: archives and
  evidence files have mode `0400`, workspace directories `0700`.

**Read next:** [Authority and policy](authority-and-policy.md) · [Actions and checks](actions-and-checks.md) · [Supervision and completion](supervision-and-completion.md)
