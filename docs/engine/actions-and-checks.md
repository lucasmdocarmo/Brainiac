# Actions and checks

**Who this is for:** An engineer who operates the Brainiac engine or changes its code and needs to
know how a workspace is changed, how a command or a build runs, and how the engine decides that the
result is proven.

This document covers the four things the engine can do to a workspace or with it: apply a patch,
run a reviewed command, run a project check (a build or a test run), and evaluate a verification
profile over the recorded results. After reading it you can write a patch proposal, preview and
apply it, describe a command for the sandbox, plan and run a Cargo or CMake/CTest check, read a
verification report, and tell from a refusal code what to fix.

## The problem

A reasoning backend (the offline `scripted` backend or a model provider) proposes edits and
commands as text. Three things go wrong if that text is acted on directly:

- **The edit lands on other content than the one it was written for.** The files changed since the
  proposal was made, and the result is a mix nobody reviewed.
- **The command does more than build.** A build script can read a credential, write outside the
  build directory or open a network connection.
- **"The tests passed" is a sentence, not a fact.** A claim in model output, or a result recorded
  for an older version of the source, says nothing about the current files.

The engine answers each one. A patch names the exact content it replaces and is refused when that
content is different. A command runs inside a macOS sandbox profile that allows only the files it
declared. A check result is stored as evidence bound to the exact source, configuration and
toolchain, and a verification profile accepts only evidence that still matches all three.

## Terms

| Term | Meaning |
|---|---|
| Operator | The person who runs `brainiac` and decides what a run may do. |
| Digest | A SHA-256 hash written as 64 lowercase hexadecimal characters. It names exact bytes. |
| Snapshot | A frozen, hashed copy of a repository's selected source files plus the configuration bundle of the run. Stored in a snapshot store. |
| Configuration | The digest of the frozen configuration bundle (Blueprint, workflow, plan, governance files). |
| Workspace | A directory the engine creates from a snapshot for one run. It has three areas: `source` (the files being changed), `build` and `scratch` (the only places a command may write). |
| Run | One execution of a task. On the command line a run is named `demo`; inside documents it is `run:demo`. |
| Lease | The exclusive lock a command takes on a workspace while it works. A second command on the same run fails with `workspace_busy`. |
| Candidate | The current content of the `source` area. Its digest is the *candidate digest*: the hash of the sorted map from each file path to its content digest and executable flag. |
| Patch proposal | A JSON document, `brainiac-patch/v1`, that lists whole-file replacements against one candidate. |
| Command specification | A JSON document, `brainiac-command/v1`, that describes one process to run: executable, arguments, environment, readable source paths, writable directories, time and output limits. |
| Toolchain profile | A JSON document, `brainiac-toolchain/v1`, in which the operator pins the installed build tools by path and digest. |
| Check adapter | The engine code that turns "build this project" or "test this project" into one command specification for a build system. Two exist: `cargo` and `cmake-ctest`. |
| Check | A JSON document, `brainiac-check/v1`, produced by `check plan`: a command specification plus the toolchain profile, the candidate it was planned for and what the adapter read from the project. |
| Resolved action | A proposal plus everything needed to execute exactly it: configuration, tool and artifact digests, resources and timeout. Passed with `--request`. |
| Action digest | The digest of a resolved action written as compact JSON with object keys sorted. |
| Grant | An operator-owned JSON file that allows one resolved action, named by its action digest. Passed with `--grant`. |
| Journal | A directory holding a database of attempts and an artifact store. The engine writes its intent there before an effect and the outcome after it. |
| Attempt | One try at one action, named `attempt:NAME`. Its state is `prepared`, `running`, `succeeded`, `failed`, `cancelled`, `rejected` or `outcome_unknown`. |
| Evidence | A stored record of what happened, bound to a candidate, a configuration and a tool digest. It is named by a digest. |
| Verification profile | A JSON document, `brainiac-verification-profile/v1`, frozen in the snapshot, that says which checks each requirement needs. |

Grants, scopes and the policy evaluator are explained in
[authority-and-policy.md](authority-and-policy.md). Snapshots, workspaces, the journal and evidence
are explained in [snapshots-workspaces-evidence.md](snapshots-workspaces-evidence.md).

## How every action runs

`patch apply`, `command run` and `check run` take the same seven options and follow the same path.

```text
brainiac patch apply | command run | check run
    --root WORKSPACES --run RUN --journal JOURNAL
    --file DOCUMENT --request ACTION --grant GRANT --attempt attempt:NAME
```

| Option | What it is |
|---|---|
| `--root`, `--run` | The workspace manager directory and the run name. The command takes the lease. |
| `--journal` | The journal directory. It must not be inside the workspace root or the project, nor contain them (`overlapping_executor_state`). |
| `--file` | The patch proposal, the command specification or the check. At most 64 KiB. |
| `--request` | The resolved action. Its digest must equal the grant's `action_digest`. |
| `--grant` | The grant. It must not be inside the workspace root, the project or the journal (`untrusted_grant_location`). |
| `--attempt` | A new attempt name: `attempt:` plus 1 to 64 letters, digits, `_` or `-`. |

The steps, in order:

1. The engine reads the document and checks its version, sizes and paths.
2. It checks that the resolved action describes exactly this document: same run, configuration,
   candidate, artifact digest, tool digest, resources and timeout. A mismatch is a refusal; no
   attempt is recorded.
3. It records the attempt in the journal together with the policy decision. A refused decision
   leaves a `rejected` attempt and returns the policy's reason code.
4. Immediately before the effect it asks the policy again with the current clock, then marks the
   attempt `running`.
5. It performs the effect.
6. It stores evidence and marks the attempt `succeeded`, `failed` or `cancelled`. If the effect
   started and its end cannot be established, the attempt becomes `outcome_unknown` and blocks
   every later dispatch on this journal until it is reconciled.

The resolved action has these fields:

| Field | Patch | Command | Check |
|---|---|---|---|
| `proposal.operation` | `{"patch/v1":{"diff":D}}` | `{"command/v1":{"spec":D}}` | `{"check/v1":{"adapter":A,"profile":P}}` |
| `proposal.effects` | `read_source`, `patch_source` | `read_source`, `execute_process` | `read_source`, `execute_process` |
| `proposal.snapshot` | The patch's `base` | The current candidate digest | The check's `candidate` |
| `artifact` | Digest of the patch | Digest of the specification | Digest of the check |
| `tool` | `patchTool` from `candidate inspect` | `executableSha256` | Digest of the toolchain profile |
| `resources` | For each change, in order: `source_read` then `source_patch` of its path | Each `sourceReads` entry as `source_read`, then `build_write`, then `scratch_write` | The command's resources, then one `toolchain_read` per read root, then one per tool path |
| `timeout_ms` | Any value above 0 that the grant allows | Equal to `timeoutMs` | Equal to the command's `timeoutMs` |

For a check, `check plan` writes the resolved action for you. For a patch and a command you write
it. `brainiac policy check` prints the action digest of any resolved action as
`decision.action_digest`.

Exit codes are the same for every command in this document:

| Code | Meaning | Where the output goes |
|---|---|---|
| 0 | Done, and the result is a success. | Standard output |
| 3 | The engine did its work and the result is not a success: a command exited non-zero, timed out or was cancelled, or required checks are not satisfied. | Standard output |
| 2 | Refused. The output is `{"schema":"brainiac-diagnostic/v1","error":"CODE"}`. | Standard error |
| 1 | The output could not be written. | — |

Add `--json` to any command for compact one-line output.

## The candidate

```text
brainiac candidate inspect --root WORKSPACES --run RUN
```

This prints the candidate digest, the configuration digest, every file's digest and executable flag,
and `patchTool`. `patchTool` is a digest of the engine's own patch code and of `Cargo.lock`; it is
the `tool` of every patch action, so evidence of a patch names the engine build that applied it.

The scan refuses a `source` area it cannot describe exactly: more than 4,096 entries, more than 32
directory levels, a file above 8 MiB, more than 32 MiB in total, a symbolic link, a hard link, a
special file, or a path that is not UTF-8. Empty directories are not part of the candidate digest.

## Patches

### The proposal

```json
{
  "apiVersion": "brainiac-patch/v1",
  "base": "<candidate digest the patch was written against>",
  "changes": [
    { "path": "src/lib.rs", "before": "<digest of the current file>", "after": "new text\n", "executable": false }
  ]
}
```

Each change replaces one whole file. `before` is the digest of the file as it is now; `null` means
the file must not exist. `after` is the complete new text; `null` deletes the file. `executable`
sets the mode of the new file (`0700` when true, `0600` when false).

A patch is **revision-checked** at two levels. `base` must equal the candidate digest, so a patch
written against an older candidate is refused as a whole (`stale_candidate`). Each `before` must
equal the digest of the file it replaces, and a file stated as absent must be absent
(`patch_conflict`). Without these checks a proposal computed from one version of a file would
overwrite another version, and the evidence of later checks would describe a file nobody proposed.

| Rule | Limit or refusal |
|---|---|
| Document size, as read and as re-serialized | 64 KiB (`patch_document_limit`) |
| Number of changes | 1 to 64 (`invalid_patch`) |
| Path | ASCII, relative, at most 32 components, no `.`, `..`, `.git`, `\`, `:` or control characters, no two paths equal when lower-cased (`unsafe_patch_path`) |
| A change with `before` and `after` both `null` | `empty_patch_change` |
| New text with a NUL byte or a recognized credential; an existing file that is not UTF-8 text | `sensitive_or_binary_patch` |
| Parent directory | Must already exist and not be a link (`unsafe_patch_parent`). A patch cannot create a directory. |
| Result | At most 4,096 files and 32 MiB (`candidate_limit`) |

The schema is printed by `brainiac patch schema` and stored in
[schemas/patch-v1.json](../../schemas/patch-v1.json).

### Preview

```text
brainiac patch preview --root WORKSPACES --run RUN --file PATCH
```

Preview checks the proposal against the candidate and prints, for each change, the old text and
the new text, both executable flags, the patch digest (`patch`) and the patch tool digest (`tool`).
It writes nothing to the workspace or to a journal. Use the two digests to write the resolved
action.

### Apply

`brainiac patch apply` checks every precondition for every change before it writes anything. It
then stores the old and the new content of each file in the journal's artifact store, stores an
*intent* record (`brainiac-patch-intent/v1`) that lists them, and records the attempt. For each
change it writes the new file under the run's own directory, syncs it, renames it into the `source`
area, and syncs the directories. A final scan must produce exactly the predicted candidate digest.
The result is `brainiac-patch-result/v1` with `before`, `after`, `intent` and `evidence`.

The repository the snapshot was taken from is never touched. A grant for a patch does not need
`reviewed_command`.

A patch with several changes is **not atomic**. It is a sequence of durable replacements. If the
process dies in the middle, some files are new and some are old, and the attempt is
`outcome_unknown`.

### Reconcile

```text
brainiac patch reconcile --root WORKSPACES --run RUN --journal JOURNAL --attempt attempt:NAME
```

Reconcile compares the candidate with the intent record and never replays the patch.

| Candidate equals | Output `state` | Attempt becomes |
|---|---|---|
| The recorded `after` digest | `succeeded` | `succeeded` |
| The recorded `before` digest | `cancelled` | `cancelled` |
| Neither | `outcome_unknown`, reason `partial_or_conflicting_patch`, with the per-file `before` and `after` blob digests | Stays `outcome_unknown` |

In the third case the operator finishes or restores the files by hand from the listed blobs,
keeping the file modes, and runs reconcile again. There is no automatic rollback. All three outputs
exit with code 0; read `state`. Interrupted staging files named `.brainiac-NAME-INDEX` can remain in
the run directory.

## Commands

### The specification

```json
{
  "apiVersion": "brainiac-command/v1",
  "executable": "/bin/cat",
  "executableSha256": "<digest of that file>",
  "argv": ["/tmp/demo/workspaces/demo/source/src/lib.rs"],
  "env": {},
  "sourceReads": ["src"],
  "buildDirectory": "cat",
  "scratchDirectory": "cat",
  "cwd": "build",
  "timeoutMs": 5000,
  "outputLimit": 4096,
  "isolation": "macos-reviewed-cooperative/v1"
}
```

All twelve fields are required. The schema is printed by `brainiac command schema` and stored in
[schemas/command-v1.json](../../schemas/command-v1.json).

| Field | Rule |
|---|---|
| `executable`, `executableSha256` | Absolute path of a regular file of at most 128 MiB. The engine hashes it before the run and refuses a different digest. |
| `argv` | At most 128 strings. An argument array, never a shell string. |
| `env` | At most 64 variables named with `A`-`Z`, `0`-`9` and `_`. `HOME`, `TMPDIR`, `PATH`, `ENV`, `BASH_ENV` and names starting with `DYLD_` or `LD_` are refused. |
| `sourceReads` | 1 to 64 paths inside the `source` area that the process may read. Each must exist. |
| `buildDirectory`, `scratchDirectory` | One directory name each, created under `build/` and `scratch/`. The only writable places. |
| `cwd` | `build` or `scratch`. |
| `timeoutMs` | 1 to 3,600,000. |
| `outputLimit` | Bytes of standard output plus standard error that are kept: at most 65,536. |
| `isolation` | `macos-reviewed-cooperative/v1` for `command run`. |

### How the sandbox works

Commands run only on macOS. The engine starts the process through Seatbelt, the macOS sandbox, with
`/usr/bin/sandbox-exec -p PROFILE EXECUTABLE ARGV...`. On another operating system the command is
refused with `unsupported_command_host`; there is no unsandboxed fallback.

The profile the engine writes for each run:

| Operation | Allowed |
|---|---|
| Read file content | The executable, `/dev/null`, the `sourceReads` paths, the two writable directories, the system runtime trees `/System`, `/usr/lib` and `/private/var/db/dyld`, and the directory entries (not the files below them) of `/`, `/usr`, `/private`, `/private/var`, `/private/var/db` and the executable's parent directories |
| Write | The build directory and the scratch directory of this command |
| Start a program | The executable itself |
| Network | Nothing |
| Everything else (file metadata, signals, memory) | Allowed |

The environment is emptied. The process receives the `env` of the specification, `HOME` and
`TMPDIR` set to the scratch directory, and `PATH=/usr/bin:/bin`. Standard input is closed.

The process is supervised as a group. The engine first starts a fixed keeper process
(`/bin/sleep`) in a new process group and records `process-group:ID` in the journal, then starts the
sandboxed process in that group. It polls output every 2 ms, reads a bounded amount per poll so that
a flood of output cannot delay the deadline, and stops when the process exits, the timeout passes or
a cancellation arrives (`SIGINT` or `SIGTERM` sent to `brainiac`). It then kills the whole group,
waits for its own two children, and observes for up to one second that the group is gone.

This sandbox is for **reviewed, cooperating programs**. The grant field `reviewed_command: true` is
the operator's statement that this exact executable and argument list was reviewed; without it the
command is refused (`command_review_required`). The sandbox is not a boundary against hostile code:
a program that leaves its process group, or a local attacker with the operator's privileges, is
outside what it contains. The qualified host is macOS 27.0.1 on arm64.

### The result

`brainiac command run` prints `brainiac-command-result/v1`:

| Field | Meaning |
|---|---|
| `success` | True only when the exit code is 0, there was no timeout or cancellation, and no stream was truncated or withheld. |
| `exit_code`, `signal` | How the process ended. When the supervisor had to kill it, `exit_code` is `null` and `signal` is 9. |
| `timed_out`, `cancelled`, `elapsed_ms` | What the supervisor observed. |
| `stdout`, `stderr` | Each has `bytes` (an array of byte values), `observed` (bytes the process wrote), `truncated` and `withheld`. |
| `evidence` | Digest of the stored evidence record. |

A stream is **withheld**, and its bytes are dropped, when it was truncated, when it contains a
recognized credential (a private-key header, or a token starting with `AKIA`, `ASIA`, `ghp_`,
`github_pat_`, `sk-ant-` or `sk-proj-`), or when it contains one of the literal strings in the
grant's `redactions`. A truncated stream is withheld so that half a secret is never kept.

Evidence is recorded for success and for failure. A passing command proves that this command passed
on this candidate. It does not prove that a feature is complete.

## Toolchain profiles

A check needs compilers, linkers and SDK files that live outside the workspace. The operator lists
them once in a toolchain profile; nothing is found through `PATH`.

```text
brainiac toolchain inspect --executable ABSOLUTE_PATH
```

This hashes one installed file and prints `{"path": ..., "sha256": ...}`, the entry to paste into
the profile. It does not execute the file.

| Field | Rule |
|---|---|
| `apiVersion` | `brainiac-toolchain/v1` |
| `tools` | 1 to 32 entries. The key is a logical name (letters, digits, `_`, at most 64 characters); the value is an absolute path and its digest. A file of at most 256 MiB. |
| `readRoots` | At most 16 canonical paths: a directory (the whole subtree becomes readable) or one file. Not the filesystem root, not the home directory or a parent of it, and not overlapping the workspace, the project or the journal. |
| `environment` | At most 32 variables added to the command's environment. |
| `rustChannel` | The Rust release the operator states these tools are, for example `1.96.0`, or `null`. |

The digest of the profile is the `tool` of every check action and the `toolchain` of the
verification profile. Tool files are hashed again before each run. The files under a read root are
not hashed: changing an SDK in place requires a new profile and new evidence. The schema is printed
by `brainiac toolchain schema` ([schemas/toolchain-v1.json](../../schemas/toolchain-v1.json)).

## Check adapters

A check adapter knows one build system. It reads the project's own declarations, builds the
default command for a phase, and classifies the output. It adds no optimization, language-standard,
warning or sanitizer flag: the project's settings decide.

| | `cargo` | `cmake-ctest` |
|---|---|---|
| Name in an options file | `"cargo"` | `"cmake_ctest"` |
| Phases | `build`, `test` | `configure`, `build`, `test` |
| Default command | `cargo build --frozen --message-format=json`, `cargo test --frozen --message-format=json` | `cmake [--preset P] -S SOURCE -B BUILD`; `cmake --build BUILD`; `ctest [--preset P] --test-dir BUILD --output-on-failure --no-tests=error` |
| Tools the profile must name | `cargo`, `rustc`, `rustdoc` | `cmake`, `ctest` |
| Environment it sets | `CARGO_HOME` (scratch directory), `CARGO_TARGET_DIR` (build directory), `CARGO_NET_OFFLINE=true`, `RUSTC`, `RUSTDOC` | None |
| Before planning | `Cargo.lock` must exist; a channel pinned in `rust-toolchain.toml` or `rust-toolchain` must equal `rustChannel` | `CMakeLists.txt` must exist |
| Before running | The build and scratch directory names must not exist yet | `build` needs a verified `configure`, `test` needs a verified `build`, on the same build directory and an unchanged build tree |

### Inspect, plan, run

```text
brainiac check inspect --root WORKSPACES --run RUN --adapter cargo|cmake-ctest
brainiac check plan    --root WORKSPACES --run RUN --file OPTIONS --toolchain TOOLCHAIN
brainiac check run     --root WORKSPACES --run RUN --journal JOURNAL --file CHECK --request ACTION --grant GRANT --attempt attempt:NAME
```

**Inspect** prints what the adapter reads from the candidate and runs nothing. For Cargo: the
declared channel, the workspace table, each package's name, edition, `rust-version`, build script
and library settings, the Cargo configuration and the lockfile digest. For CMake: literal
`set(CMAKE_CXX_STANDARD ...)`, `set(CMAKE_CXX_COMPILER ...)` and `set(CMAKE_BUILD_TYPE ...)` lines
of the root `CMakeLists.txt` and the preset files. These are declarations; the build tool decides
the effective settings.

**Plan** takes an options file (`brainiac-check-options/v1`, see
[examples/checks/](../../examples/checks/rust-test.json)) and a toolchain profile and prints three
things: `check` (the `brainiac-check/v1` document), `request` (the resolved action) and
`actionDigest`. It runs nothing and creates no grant. Save `check` and `request` as two files, and
write a grant that names `actionDigest`, covers every resource in `request.resources` in all four
scopes, declares the isolation kinds `filesystem`, `network` and `process_tree`, and sets
`reviewed_command` to true.

| Option field | Meaning |
|---|---|
| `adapter`, `phase` | Which adapter and which phase. |
| `action`, `task` | The `action:` and `task:` identifiers for the resolved action. A retry needs a new action identifier. |
| `dependencies` | Action identifiers of earlier checks this one relies on. |
| `buildDirectory`, `scratchDirectory` | One directory name each. |
| `timeoutMs`, `outputLimit` | As in a command specification. |
| `preset` | A CMake preset name for `configure` or `test`, or `null`. Not supported for Cargo or for the CMake `build` phase. |
| `arguments` | Extra arguments appended to the default command. |
| `explicitTool` | A tool name from the profile. When set, `arguments` is the complete argument list and the default command is not used. |

**Run** executes the check's command in the same sandbox as `command run`, with the profile
`macos-reviewed-toolchain/v1`. That profile additionally allows reading the toolchain's read roots,
and starting the profile's tools and any program under the build and scratch directories, which is
how a freshly built test binary can run. `check plan` puts every top-level name of the candidate in
`sourceReads`, so the whole `source` area is readable; it stays read-only and is the working
directory. `PATH` is the tools' directories followed by `/usr/bin:/bin`. Before it runs, the engine
refuses a check whose recorded declarations differ from the project now
(`stale_check_declarations`).

The result is `brainiac-check-result/v1`: the command result plus a `check` object.

| `check.status` | When |
|---|---|
| `passed` | Exit code 0, complete output and, for a test phase, at least one test counted. |
| `compile_failed` | Cargo reported a compiler error, or the build phase exited non-zero. |
| `tests_failed` | The test phase exited non-zero. |
| `configure_failed` | The configure phase exited non-zero. |
| `dependency_unavailable` | Cargo could not resolve a dependency offline. |
| `toolchain_incompatible` | Cargo reported that the compiler is older than the project requires. |
| `no_tests` | The test phase ran no tests. An empty suite does not pass. |
| `output_incomplete` | A stream was truncated or withheld, or the summary itself contained a secret. |
| `unsupported_output` | A CMake build tree could not be read: missing, above the candidate limits, or containing a link. |
| `timed_out`, `cancelled` | The supervisor stopped the process. |

`check.tests_run` comes from the `test result:` lines of the default Rust test harness, or from the
CTest summary line. A custom harness that prints neither cannot pass a test phase. For CMake the
result also carries `buildDigest` (the digest of the build tree) and `build_metadata` (selected
`CMakeCache.txt` entries and the identity of `compile_commands.json`).

The schemas are printed by `brainiac check schema` and `brainiac check options-schema`
([schemas/check-v1.json](../../schemas/check-v1.json),
[schemas/check-options-v1.json](../../schemas/check-options-v1.json)).

## Verification profiles

One passing check says one command passed. A verification profile says which checks a run needs and
reads the journal to see whether each one is proven for the current candidate.

The profile is part of the configuration bundle. A Blueprint names it in `governance.checks`,
relative to the bundle root, and `snapshot capture` freezes it. Editing the live file afterwards
does not change an existing run.

```json
{
  "apiVersion": "brainiac-verification-profile/v1",
  "id": "feature.standard",
  "risk": "standard",
  "toolchain": "<digest of the toolchain profile>",
  "requirements": [ { "id": "REQ-001", "checks": ["build", "behavior-tests"] } ],
  "optionalChecks": ["benchmark"],
  "performanceRequired": false
}
```

| Field | Rule |
|---|---|
| `id` | Letters, digits, `-`, `_`, `.`; at most 128 characters. |
| `risk` | `docs_only`, `standard` or `elevated`. |
| `toolchain` | Checks run with another toolchain profile are `stale`. |
| `requirements` | 1 to 64. The identifiers must be exactly the requirements of the frozen plan (`requirement_profile_coverage_mismatch`). Each names 1 to 32 distinct checks. |
| `optionalChecks` | At most 64 distinct names. They are reported and never block. |
| `performanceRequired` | When true, `benchmark` is required. |

```text
brainiac verify evaluate --root WORKSPACES --run RUN --store STORE --journal JOURNAL --file REQUEST
```

`REQUEST` is `{"actions": {"CHECK NAME": "action:ID", ...}}`: for each check, the one action whose
result is to be judged. The engine does not search for "some passing attempt". The request file
must be outside the workspace root, the project and the journal.

**Which checks are required.** The union of: the Blueprint's `verification.required` list; `build`
and `behavior-tests`; every check named by a requirement; `sanitizer` when `risk` is `elevated`;
`benchmark` when `performanceRequired` is true.

**How each check is judged.**

| Check name | Judged by |
|---|---|
| `build`, `behavior-tests`, `configure` | The recorded action named in the request. It must be a check of the run's language adapter (`cargo` for a Rust Blueprint, `cmake-ctest` for C++), in the matching phase, for the current candidate, configuration and profile toolchain, with verified evidence produced by the engine's command runner, complete output, exit code 0, status `passed` and, for tests, at least one test. `configure` is `unsupported` for Rust. |
| `review` | A host-attested independent review recorded by the workflow supervisor for the current candidate. |
| `requirement-coverage` | The workflow supervisor's requirement coverage record. |
| Any other name, including `sanitizer` and `benchmark` | Nothing. The status is `unsupported`, reason `check_adapter_not_implemented`. |

With `risk: docs_only`, `build`, `behavior-tests` and `configure` are `not_applicable` when no
requirement names them. The profile is refused (`docs_only_profile_has_code_changes`) unless every
changed path is a non-executable `.md`, `.rst` or `.txt` file at the top level or under `docs/`.
A file named `CMakeLists.txt` is build logic and never counts as documentation, wherever it is.

**The verdict.** The report, `brainiac-verification-report/v1`, lists one row per check with
`required`, the `requirements` it covers, `status`, `reason` and `evidence`. `checksSatisfied` is
true when every required row is `passed` or `not_applicable`. The report is stored in the journal's
artifact store and its digest is printed as `id`. Exit code 0 when `checksSatisfied` is true, 3 when
it is false.

| `status` | `reason` values |
|---|---|
| `passed` | `verified_native_check`, `host_attested_independent_review`, `native_requirement_coverage` |
| `not_applicable` | `only_nonexecutable_documentation_changed` |
| `missing` | `no_action_selected`, `action_not_recorded`, `not_executed`, `no_evidence`, or the supervisor's code such as `review_missing` or `coverage_workflow_missing` |
| `stale` | `candidate_configuration_or_toolchain_changed` |
| `unsupported` | `check_adapter_not_implemented`, `not_a_native_check`, `wrong_language_adapter` |
| `invalid_evidence` | `check_spec_unavailable`, `check_identity_mismatch`, `evidence_verification_failed`, `incomplete_or_wrong_provenance`, `payload_unavailable`, `invalid_result`, `wrong_check_result`, `passing_result_not_verified` |
| `outcome_unknown`, `rejected`, `cancelled` | `execution_not_reconciled`, `admission_refused`, `execution_cancelled` |
| A check status such as `tests_failed` | `native_check_did_not_pass` |

`checksSatisfied` covers the configured checks only. It is not an approval and not the decision
that a feature is complete; that decision is described in
[supervision-and-completion.md](supervision-and-completion.md). The schemas are printed by
`brainiac verify schema` and `brainiac verify request-schema`
([schemas/verification-profile-v1.json](../../schemas/verification-profile-v1.json),
[schemas/verification-request-v1.json](../../schemas/verification-request-v1.json)).

## Worked example

This example was run on macOS 27.0.1 (arm64) with Rust 1.96.0. The scratch folder is shown as
`/tmp/demo`. The outputs are the real ones; `jq` is used where an output is long.

The setup, described in [snapshots-workspaces-evidence.md](snapshots-workspaces-evidence.md):

- `/tmp/demo/project` is a Git worktree root (`snapshot capture` requires one) with four files:
  `Cargo.toml` (package `demo`, edition 2024), `Cargo.lock`, `rust-toolchain.toml` (channel
  `1.96.0`) and `src/lib.rs` (a function `double` and one test).
- `/tmp/demo/bundle` is a copy of [examples/](../../examples/README.md). In
  `governance/verification.json` the placeholder `toolchain` is replaced by the digest of the
  toolchain profile used below.
- `/tmp/demo/store`, `/tmp/demo/workspaces` and `/tmp/demo/journal` are empty directories.
  `/tmp/demo/host` holds the operator's files.

```bash
brainiac snapshot capture --project /tmp/demo/project --bundle /tmp/demo/bundle \
    --file blueprints/rust-governed-feature.json --plan plans/feature.json \
    --policy policies/source.json --store /tmp/demo/store
brainiac workspace create --root /tmp/demo/workspaces --run demo --store /tmp/demo/store \
    --snapshot 39a446b3665e39ae475bc8bd220100c44143cd9dc0b072d22d827c6dc525fe5f
```

The capture printed the snapshot identifier `39a446b3…` used by the second command, with
`"sourceFiles": 4`. The workspace record printed `"state": "ready"`.

### Step 1: read the candidate

```console
$ brainiac candidate inspect --root /tmp/demo/workspaces --run demo
{
  "candidate": "33a07109fa6c51567d3a5a3da178428f94373ba632c9ab2a71468ca0bc8fa231",
  "configuration": "1868218e11577d569d6a73c2944f22ca9ee2cbd381c5ff00384732f77da4cd15",
  "files": {
    "Cargo.lock": {
      "executable": false,
      "sha256": "1701ca91c4a059fc96c7e907b3f21b14246c59615214e10eeb7f5ebe6c6426a6"
    },
…
    "src/lib.rs": {
      "executable": false,
      "sha256": "d643062c62a53df2d9413f6552867541507c6bdfee85e570f12147c7aa40cdc9"
    }
  },
  "patchTool": "116892114efc856e0a307ea6df10a84a88718ce717a7193641662056e3b3a255",
  "schema": "brainiac-candidate/v1"
}
```

### Step 2: preview a patch

`/tmp/demo/host/patch.json` replaces `src/lib.rs` so that `double` returns `Option<u32>` and adds a
second test. `base` is the candidate digest and `before` is the file digest from step 1.

```console
$ brainiac patch preview --root /tmp/demo/workspaces --run demo --file /tmp/demo/host/patch.json
{
  "base": "33a07109fa6c51567d3a5a3da178428f94373ba632c9ab2a71468ca0bc8fa231",
  "changes": [
    {
      "after": "pub fn double(n: u32) -> Option<u32> {\n    n.checked_mul(2)\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn doubles() {\n        assert_eq!(super::double(2), Some(4));\n    }\n\n    #[test]\n    fn overflow_is_none() {\n        assert_eq!(super::double(u32::MAX), None);\n    }\n}\n",
      "before": "pub fn double(n: u32) -> u32 {\n    n * 2\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn doubles() {\n        assert_eq!(super::double(2), 4);\n    }\n}\n",
      "new_executable": false,
      "old_executable": false,
      "path": "src/lib.rs"
    }
  ],
  "format": "whole-file-replacement",
  "patch": "fc98a113fca5fb6dd046a48256ab681cf0dcf6809d41a7163c3d45e438f11312",
  "schema": "brainiac-patch-preview/v1",
  "tool": "116892114efc856e0a307ea6df10a84a88718ce717a7193641662056e3b3a255"
}
```

A copy of the patch whose `before` digest is wrong by one character is refused, with exit code 2:

```console
$ brainiac patch preview --root /tmp/demo/workspaces --run demo --file /tmp/demo/host/conflict.json
{
  "error": "patch_conflict",
  "schema": "brainiac-diagnostic/v1"
}
```

### Step 3: apply the patch

The resolved action, `/tmp/demo/host/patch-action.json`, uses the two digests from the preview:

```json
{
  "proposal": {
    "id": "action:patch-1",
    "task": "task:parser",
    "run": "run:demo",
    "snapshot": "33a07109fa6c51567d3a5a3da178428f94373ba632c9ab2a71468ca0bc8fa231",
    "operation": { "patch/v1": { "diff": "fc98a113fca5fb6dd046a48256ab681cf0dcf6809d41a7163c3d45e438f11312" } },
    "effects": ["read_source", "patch_source"]
  },
  "configuration": "1868218e11577d569d6a73c2944f22ca9ee2cbd381c5ff00384732f77da4cd15",
  "tool": "116892114efc856e0a307ea6df10a84a88718ce717a7193641662056e3b3a255",
  "artifact": "fc98a113fca5fb6dd046a48256ab681cf0dcf6809d41a7163c3d45e438f11312",
  "environment": "local",
  "resources": [
    { "area": "source_read", "name": "src/lib.rs" },
    { "area": "source_patch", "name": "src/lib.rs" }
  ],
  "timeout_ms": 1000
}
```

The grant, `/tmp/demo/host/patch-grant.json`, uses the same scope four times. `SCOPE` in the grant
below stands for this object:

```json
{
  "effects": ["read_source", "patch_source"],
  "resources": [
    { "area": "source_read", "name": "src" },
    { "area": "source_patch", "name": "src" }
  ],
  "max_timeout_ms": 5000,
  "approval_required": false,
  "isolation": []
}
```

The grant:

```text
{
  "grant": "grant:demo", "revision": 1, "expires_at_ms": 4102444800000, "revoked": false,
  "host": SCOPE, "project": SCOPE, "run": SCOPE, "backend": SCOPE,
  "snapshot": "33a07109fa6c51567d3a5a3da178428f94373ba632c9ab2a71468ca0bc8fa231",
  "configuration": "1868218e11577d569d6a73c2944f22ca9ee2cbd381c5ff00384732f77da4cd15",
  "run_id": "run:demo",
  "action_digest": "1c2a756fdb59c7cb2ada07c70bf5febd25db21684f3a35dd22d4db4891928d6b",
  "redactions": [],
  "reviewed_command": false
}
```

A grant whose `action_digest` is all zeros is refused before anything is recorded. The real grant
applies the patch:

```console
$ brainiac patch apply --root /tmp/demo/workspaces --run demo --journal /tmp/demo/journal \
    --file /tmp/demo/host/patch.json --request /tmp/demo/host/patch-action.json \
    --grant /tmp/demo/host/bad-grant.json --attempt attempt:patch-1
{
  "error": "operator_action_mismatch",
  "schema": "brainiac-diagnostic/v1"
}
$ brainiac patch apply --root /tmp/demo/workspaces --run demo --journal /tmp/demo/journal \
    --file /tmp/demo/host/patch.json --request /tmp/demo/host/patch-action.json \
    --grant /tmp/demo/host/patch-grant.json --attempt attempt:patch-1
{
  "after": "ec0dd553407d7cc9fd073e121e79b2db6a40e2ffae7a7eca0041dcd02a34747a",
  "before": "33a07109fa6c51567d3a5a3da178428f94373ba632c9ab2a71468ca0bc8fa231",
  "evidence": "54a9263af289285b5289e198a9c318522cab89af4e5bac8d181190029596c029",
  "intent": "578a7208a694c0431f0033099244aeae0dbf07856e8f8734c09c043d8d3f3643",
  "schema": "brainiac-patch-result/v1"
}
```

The candidate digest is now `ec0dd553…`. The file `/tmp/demo/project/src/lib.rs` still has its
original content. Previewing the same patch again returns `stale_candidate`.

### Step 4: describe the toolchain

```console
$ brainiac toolchain inspect --executable /Library/Developer/CommandLineTools/usr/bin/clang
{
  "path": "/Library/Developer/CommandLineTools/usr/bin/clang",
  "sha256": "1590ac950a3d627817d09ade5cb60b2115f17a72182a3141e010b4bcc482a0c9"
}
$ brainiac toolchain inspect --executable cargo
{
  "error": "absolute_tool_path_required",
  "schema": "brainiac-diagnostic/v1"
}
```

`/tmp/demo/host/toolchain.json` has five such entries. `RUST` stands for the directory of the
installed Rust 1.96.0 toolchain (the output of `rustup which rustc` without `/bin/rustc`) and `CLT`
for `/Library/Developer/CommandLineTools`. `cargo test` links a test program, so the profile names
the C compiler and the linker and allows reading the SDK inside `CLT`. The read root
`/private/etc/ssl/openssl.cnf` and the `OPENSSL_CONF` variable are taken from the profile the
engine's own tests use ([tests/support/native.rs](../../tests/support/native.rs)).

```json
{
  "apiVersion": "brainiac-toolchain/v1",
  "tools": {
    "cargo":   { "path": "RUST/bin/cargo",    "sha256": "fec239e6b74df873f54ef52912bfcfcc8d8414bc14a7ae1e0be80460bae72841" },
    "rustc":   { "path": "RUST/bin/rustc",    "sha256": "c5922366bfe3d6d028a65d626f4e629b3adad066995cf0b60c8a4b617bba5ffe" },
    "rustdoc": { "path": "RUST/bin/rustdoc",  "sha256": "702eb65b0e89c984a8466468d41c0e82fb6db5396a5bdd47d25c053fc346287f" },
    "cc":      { "path": "CLT/usr/bin/clang", "sha256": "1590ac950a3d627817d09ade5cb60b2115f17a72182a3141e010b4bcc482a0c9" },
    "ld":      { "path": "CLT/usr/bin/ld",    "sha256": "374d9f0713bce2c8a9e1e82bde51615d5433516a10d99b63107eb6ee70542e4c" }
  },
  "readRoots": ["RUST", "CLT", "/private/etc/ssl/openssl.cnf"],
  "environment": {
    "SDKROOT": "CLT/SDKs/MacOSX27.0.sdk",
    "OPENSSL_CONF": "/dev/null",
    "CC": "CLT/usr/bin/clang",
    "CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER": "CLT/usr/bin/clang"
  },
  "rustChannel": "1.96.0"
}
```

### Step 5: inspect, plan and run a check

```console
$ brainiac check inspect --root /tmp/demo/workspaces --run demo --adapter cargo
{
  "adapter": "cargo",
  "cargoConfiguration": {},
  "declaredChannel": "1.96.0",
  "interpretation": "declarations; Cargo resolves effective settings under the selected toolchain",
  "lockfile": {
    "executable": false,
    "sha256": "1701ca91c4a059fc96c7e907b3f21b14246c59615214e10eeb7f5ebe6c6426a6"
  },
  "packages": [
    {
      "build": null,
      "edition": "2024",
      "lib": null,
      "manifest": "Cargo.toml",
      "name": "demo",
      "rustVersion": "1.96"
    }
  ],
  "workspace": null
}
```

The same command with `--adapter cmake-ctest` is refused with `cmake_manifest_missing`: this
project has no `CMakeLists.txt`.

Plan the test phase with [examples/checks/rust-test.json](../../examples/checks/rust-test.json).
The full output is 185 lines, so it is saved and summarized:

```console
$ brainiac check plan --root /tmp/demo/workspaces --run demo \
    --file /tmp/demo/host/rust-test.json --toolchain /tmp/demo/host/toolchain.json > test-plan.json
$ jq '{actionDigest, tool: .request.tool, artifact: .request.artifact, argv: .check.command.argv, cwd: .check.command.cwd, isolation: .check.command.isolation, sourceReads: .check.command.sourceReads}' test-plan.json
{
  "actionDigest": "aa870139eede8e96e2bacac070badbb54925d98cb29fb758818c3a6a67bc149e",
  "tool": "7a680bad9f604f87d6f8d83734fdef4194d7890169dc03a16cbd9acb9d4d06b3",
  "artifact": "f0b6112520f634c90aa8f5393bc5671379c32b27f93292f4fbaed32bc2e11588",
  "argv": [
    "test",
    "--frozen",
    "--message-format=json"
  ],
  "cwd": "source",
  "isolation": "macos-reviewed-toolchain/v1",
  "sourceReads": [
    "Cargo.lock",
    "Cargo.toml",
    "rust-toolchain.toml",
    "src"
  ]
}
$ jq -c '[.request.resources[].area] | group_by(.) | map({(.[0]): length}) | add' test-plan.json
{"build_write":1,"scratch_write":1,"source_read":4,"toolchain_read":8}
```

`tool` is the digest of the toolchain profile: the value placed in `governance/verification.json`
before the capture. `.check` is saved as `test-check.json` and `.request` as `test-request.json`.
The grant `test-grant.json` names `actionDigest`, lists the fourteen resources in each scope, and
has `"isolation": ["filesystem","network","process_tree"]` and `"reviewed_command": true`. With
`reviewed_command` false the run is refused with `command_review_required`.

```console
$ brainiac check run --root /tmp/demo/workspaces --run demo --journal /tmp/demo/journal \
    --file /tmp/demo/host/test-check.json --request /tmp/demo/host/test-request.json \
    --grant /tmp/demo/host/test-grant.json --attempt attempt:rust-test > test-result.json
$ jq '{success, exit_code, timed_out, evidence, check: (.check | del(.declarations, .diagnostics))}' test-result.json
{
  "success": true,
  "exit_code": 0,
  "timed_out": false,
  "evidence": "d8da91841b458d8706489cc953fbc5567b942a794a05008cb8e362bc3e087f32",
  "check": {
    "adapter": "cargo",
    "buildDigest": null,
    "build_metadata": null,
    "phase": "test",
    "status": "passed",
    "tests_run": 2
  }
}
```

Exit code 0. The full result also has `stdout` and `stderr` (byte arrays with their `observed`,
`truncated` and `withheld` fields), `check.declarations` (what `check inspect` printed) and
`check.diagnostics`. `diagnostics` holds every output line that contains `error`, `failed` or
`FAILED`, so this passing run lists its two `test result: ok. … 0 failed …` lines there. The
build phase
([examples/checks/rust-build.json](../../examples/checks/rust-build.json), action
`action:rust-build`) was planned and run the same way before the test phase and passed.

### Step 6: evaluate the verification profile

[examples/governance/evaluate.json](../../examples/governance/evaluate.json) maps `build` to
`action:rust-build` and `behavior-tests` to `action:rust-test`.

```console
$ brainiac verify evaluate --root /tmp/demo/workspaces --run demo --store /tmp/demo/store \
    --journal /tmp/demo/journal --file /tmp/demo/host/evaluate.json > report.json
$ jq -c '.report.checks[] | {id, required, status, reason}' report.json
{"id":"behavior-tests","required":true,"status":"passed","reason":"verified_native_check"}
{"id":"benchmark","required":false,"status":"unsupported","reason":"check_adapter_not_implemented"}
{"id":"build","required":true,"status":"passed","reason":"verified_native_check"}
{"id":"requirement-coverage","required":true,"status":"missing","reason":"coverage_workflow_missing"}
{"id":"review","required":true,"status":"missing","reason":"review_missing"}
$ jq '{id, checksSatisfied: .report.checksSatisfied, changedPaths: .report.changedPaths}' report.json
{
  "id": "201e2b5ad68df6c401613d20347d05d26ff36c8184f87dce1a22b588dfe4f05a",
  "checksSatisfied": false,
  "changedPaths": [
    "src/lib.rs"
  ]
}
```

Exit code 3. `build` and `behavior-tests` are proven, each row carrying the evidence digest of its
check run. `checksSatisfied` is false because the Blueprint also requires `review` and
`requirement-coverage`, and this run has no workflow that produced them. The optional `benchmark`
row does not block. A request that names a check outside the profile is refused:

```console
$ brainiac verify evaluate --root /tmp/demo/workspaces --run demo --store /tmp/demo/store \
    --journal /tmp/demo/journal --file /tmp/demo/host/bad-eval.json
{
  "error": "unexpected_evaluation_action",
  "schema": "brainiac-diagnostic/v1"
}
```

### Step 7: see the sandbox deny a read

A command specification like the one in [Commands](#the-specification) runs `/bin/cat` with
`sourceReads: ["src"]`. Asked to print `source/src/lib.rs` it succeeds. A second specification asks
for `source/Cargo.toml`, which is not under `src`:

```console
$ brainiac command run --root /tmp/demo/workspaces --run demo --journal /tmp/demo/journal \
    --file /tmp/demo/host/cat-denied-command.json --request /tmp/demo/host/cat-denied-action.json \
    --grant /tmp/demo/host/cat-denied-grant.json --attempt attempt:cat-denied > cat-denied.out
$ jq '{success, exit_code, stderr: (.stderr.bytes | implode)}' cat-denied.out
{
  "success": false,
  "exit_code": 1,
  "stderr": "cat: /tmp/demo/workspaces/demo/source/Cargo.toml: Operation not permitted\n"
}
```

Exit code 3: the command ran and failed, the attempt is `failed`, and evidence of the failure is
stored. This is a result, not a refusal.

The CMake/CTest adapter is not part of this example. Its flow (configure, then plan and run build
against the resulting tree, then plan and run test) is exercised by
[tests/m2_checks.rs](../../tests/m2_checks.rs) with the options files in `examples/checks/`.

## Refusals

A refusal prints `{"schema":"brainiac-diagnostic/v1","error":"CODE"}` on standard error and exits
with code 2. Refusals in the first four tables happen before the effect starts.

### Command line, inputs and locations

| Code | Meaning | What to do |
|---|---|---|
| `invalid_arguments` | A missing, repeated or unknown option. | Use exactly the options shown in `brainiac --help`. |
| `input_unreadable`, `input_limit`, `invalid_document` | A file cannot be opened, is above 64 KiB or nested deeper than 32 levels, or is not the expected JSON (an unknown field is an error). | Fix the file. |
| `invalid_workspace_root`, `invalid_journal_root`, `invalid_store_root`, `invalid_operator_grant` | The path does not exist. | Create the directory or correct the path. |
| `unowned_workspace`, `workspace_not_ready`, `workspace_busy` | No such run under this root, the run is not ready, or another command holds the lease. | Check `--root` and `--run`; wait for the other command. |
| `overlapping_executor_state` | The journal is inside the workspace root or the project, or contains one of them (for `verify evaluate`, also the request file inside the journal). | Keep the journal in its own directory. |
| `untrusted_grant_location` | The grant file is inside the workspace root, the project or the journal. | Keep grants in a separate operator directory. |
| `overlapping_governance_store`, `untrusted_governance_request` | For `verify evaluate`: the snapshot store overlaps the workspace root or the project, or the request file is inside one of them. | Move the store or the file. |
| `invalid_attempt` | `--attempt` is not `attempt:` plus a valid name. | Rename it. |
| `operator_action_mismatch` | The digest of `--request` is not the grant's `action_digest`. | The grant is for another action. Recompute the digest and issue a new grant. |
| `command_review_required` | The grant has `reviewed_command: false` for a command or a check. | Review the command, then set it to true. |
| `empty_redaction_pattern` | A `redactions` entry is the empty string. | Remove it. |

### Policy and journal

The policy's reason codes are explained in [authority-and-policy.md](authority-and-policy.md). The
ones met most often here:

| Code | Meaning | What to do |
|---|---|---|
| `host_grant_inactive` | The grant is expired or revoked. | Issue a new grant. |
| `stale_action` | The grant's `snapshot`, `configuration` or `run_id` differs from the action's. | Issue a grant for the current candidate. |
| `outside_authority` | An effect, a resource or the timeout is not covered by all four scopes. | Widen the scope that is too narrow, or narrow the action. |
| `isolation_unavailable` | A command or check, and a scope does not declare `filesystem`, `network` and `process_tree`. | Declare the isolation in every scope. |
| `approval_required` | A scope sets `approval_required`. The command line cannot supply an approval. | Use a scope without it. |
| `unsupported_operation`, `unsupported_action_effect`, `underdeclared_effects`, `missing_resource_or_budget`, `invalid_resource`, `unbound_effect`, `patch_artifact_mismatch` | The resolved action is malformed for its operation. | Write it as the table in [How every action runs](#how-every-action-runs) says. |
| `action_identity_conflict` | This action identifier is already recorded with another attempt name or other content. | After a `rejected` attempt, use a new action identifier and a new attempt name. |
| `invalid_attempt_transition` | The attempt exists and is not in the state the step needs, for example a retry of a `rejected` attempt. | Use a new action identifier and attempt name. |
| `unreconciled_or_active_action` | Another attempt in this journal is `running` or `outcome_unknown`. | Reconcile it first. |
| `invalid_action`, `invalid_dependency`, `unknown_dependency`, `dependency_incomplete` | The action is above 64 KiB or contains a credential; a dependency is repeated, names the action itself, is not recorded, or has not succeeded with verified evidence. | Fix the action or run the dependency first. |
| `journal_database_error` | The journal database could not be read or written. | Check the journal directory. |

### Candidate and patch

| Code | Meaning | What to do |
|---|---|---|
| `candidate_limit`, `candidate_depth_limit`, `candidate_file_limit` | The `source` area, or the patched result, exceeds 4,096 entries, 32 levels, 8 MiB per file or 32 MiB in total. | The project is too large for this version. |
| `unsafe_candidate_entry`, `hardlinked_candidate`, `unsafe_candidate_path`, `unsupported_path_encoding`, `candidate_unreadable` | A link, a special file, a forbidden name or an unreadable entry in the `source` area. | Remove the entry from the workspace. |
| `patch_document_limit`, `invalid_patch`, `unsafe_patch_path`, `empty_patch_change`, `sensitive_or_binary_patch`, `unsafe_patch_parent` | The proposal breaks a rule in [The proposal](#the-proposal). | Fix the proposal. |
| `stale_candidate` | `base`, or the action's `snapshot`, is not the current candidate digest. | Run `candidate inspect` and write the proposal against the current candidate. |
| `patch_conflict`, `patch_read_failed` | A `before` digest, an executable flag or the existence of a file is not as stated, or the file is hard-linked or unreadable. | Re-read the file and correct `before`. |
| `patch_action_mismatch` | The resolved action does not describe this patch. | Rebuild the action from the preview's `patch` and `tool` and the paths in order. |
| `patch_stage_failed`, `patch_sync_failed`, `patch_replace_failed`, `patch_delete_failed`, `candidate_changed_during_patch` | Writing failed after the attempt started, or the final scan did not match. The attempt is `outcome_unknown`. | Run `patch reconcile`. |
| `unknown_attempt`, `missing_patch_intent`, `invalid_patch_intent`, `patch_run_mismatch` | Reconcile: the attempt does not exist, is not a patch attempt, or belongs to another run or configuration. | Check `--attempt` and `--run`. |
| `reconciliation_required` | Reconcile was asked for an attempt that is not `outcome_unknown`. | Nothing to do: the attempt already has a final state. |

### Command, toolchain and check, before the process starts

| Code | Meaning | What to do |
|---|---|---|
| `command_document_limit`, `invalid_command`, `invalid_command_scope`, `invalid_command_environment`, `sensitive_or_oversized_command` | The specification breaks a rule in [The specification](#the-specification), or contains a credential. | Fix the specification. |
| `unsupported_command_isolation` | Wrong `apiVersion`, or an `isolation` other than the one for this command. | Use `macos-reviewed-cooperative/v1` with `command run`. A check carries `macos-reviewed-toolchain/v1`. |
| `unsupported_command_host` | The engine is not running on macOS. | Run on macOS. |
| `command_action_mismatch` | The resolved action does not describe this specification or check. | Rebuild the action; for a check, use the `request` printed by `check plan`. |
| `command_cancelled_before_dispatch` | A cancellation arrived before the start. | Run again with a new attempt name. |
| `executable_unavailable`, `executable_read_limit`, `executable_digest_mismatch` | The executable is missing, above 128 MiB, or not the bytes that were reviewed. | Correct the path or inspect the file again and review the change. |
| `unsafe_command_source` | A `sourceReads` path does not exist in the workspace's source tree, or is not a plain file or directory. | Correct the path. Nothing was journaled and no directory was created. |
| `absolute_tool_path_required`, `toolchain_unavailable`, `unsupported_tool_file`, `toolchain_digest_mismatch`, `invalid_tool_digest` | A tool path is relative, missing, not a regular file of at most 256 MiB, or changed since it was inspected; or the profile lacks a tool name the adapter needs. | Fix the profile with `toolchain inspect`. |
| `invalid_toolchain`, `unsafe_toolchain_root`, `unsafe_toolchain_path`, `overlapping_toolchain_boundary` | The profile breaks a rule in [Toolchain profiles](#toolchain-profiles); a tool directory contains `:`; or a path overlaps the workspace, the project or the journal. | Fix the profile. |
| `unsupported_check` | An unknown `--adapter`, a wrong `apiVersion` in the check, or the `configure` phase with Cargo. | Use `cargo` or `cmake-ctest`. |
| `check_document_limit`, `invalid_check_document`, `unsupported_check_options`, `invalid_check_directory`, `unbound_check_tool` | The options or the check is too large, malformed, has the wrong version or a bad directory name, or its executable is not a tool of its profile. | Fix the file; produce checks with `check plan`. |
| `cargo_manifest_missing`, `invalid_cargo_manifest`, `invalid_cargo_config`, `ambiguous_rust_toolchain`, `invalid_toolchain_pin`, `cmake_manifest_missing`, `invalid_cmake_presets`, `project_manifest_limit`, `invalid_project_manifest` | The project's own build files are missing, unparsable, above 64 KiB, or both `rust-toolchain` and `rust-toolchain.toml` exist. | Fix the project, or use the other adapter. |
| `toolchain_pin_mismatch`, `lockfile_required` | The project pins another Rust channel than `rustChannel`, or has no `Cargo.lock`. | Use a profile for the pinned channel; add the lockfile to the snapshot. |
| `unsupported_cargo_preset`, `unsupported_check_phase`, `build_preset_requires_explicit_command` | A preset where none is supported, or the `configure` phase in Cargo options. | Remove `preset`, or use `explicitTool` with the full arguments. |
| `invalid_run`, `invalid_configuration` | The run name or the configuration digest cannot be written as an identifier (a run name needs letters, digits, `_` or `-`, at most 64). | Create the workspace under a conforming run name. |
| `fresh_cargo_directories_required` | The build or scratch directory of a Cargo check already exists. | Plan again with unused directory names. |
| `stale_check_declarations`, `check_binding_mismatch` | The project's declarations, or the candidate, configuration or run, changed since `check plan`. | Plan again. |
| `matching_check_dependency_required`, `stale_build_artifacts`, `build_artifacts_unavailable` | CMake: no verified earlier phase on this build directory, the build tree changed since the plan, or it does not exist. | Run the earlier phase, then plan this one. |
| `missing_check_evidence`, `invalid_check_evidence` | A dependency's evidence is absent or unreadable. | Run the dependency again under a new action identifier. |

### After the attempt is marked running

These leave the attempt `outcome_unknown`. Nothing is retried automatically. `patch reconcile`
settles a patch attempt. A command or check attempt is settled by the workflow supervisor: when any
`brainiac workflow` command opens the run, it observes whether the recorded process group is gone
and, if so, records the attempt as `cancelled`. No standalone command does this.

| Code | Meaning | What to do |
|---|---|---|
| `command_directory_failed`, `unsafe_command_directory`, `unsafe_command_path` | A writable directory could not be created or is a link, or a path contains a control character. | The process never ran, but the attempt is `outcome_unknown` and has no process group to observe: see [the review](review-2026-12.md), finding E-2. |
| `unsafe_command_source` (raised here only if a `sourceReads` path disappears between admission and dispatch) | The path existed when the request was admitted and is gone now. | As above. |
| `process_pipe_failed`, `process_group_create_failed`, `process_spawn_failed`, `process_output_failed`, `process_wait_failed`, `process_group_stop_failed`, `missing_child`, `missing_group_leader` | The supervisor could not create, read or stop the process. | Check that no process of the group is alive before any retry. |
| `process_group_drain_unknown` | The group was still present one second after it was killed. | Wait until the group is gone. Never signal the recorded group number by hand: it may have been reused. |
| `source_changed_during_command` | The candidate differs after the command. | Find what wrote to `source`; the result is not usable. |
| `invalid_check`, `invalid_check_summary`, `invalid_command_result`, `invalid_evidence_id` | The engine could not serialize its own record. | Report it as a defect. |

### Verification

| Code | Meaning | What to do |
|---|---|---|
| `governance_not_configured`, `missing_frozen_configuration` | The run's Blueprint has no `governance.checks`, or the file is not in the snapshot. | Capture with a Blueprint that names a profile. |
| `frozen_configuration_mismatch`, `missing_frozen_blueprint`, `invalid_frozen_blueprint`, `missing_frozen_plan`, `invalid_frozen_plan` | The snapshot in `--store` is not the one this workspace was created from, or it is damaged. | Use the run's own store. |
| `governance_input_limit`, `invalid_governance_document` | The profile or the request is above 64 KiB, too deep, has an unknown or repeated key, or is not valid JSON. | Fix the file. |
| `invalid_verification_profile`, `invalid_requirement_checks`, `invalid_optional_checks` | The profile breaks a rule in [Verification profiles](#verification-profiles). Reported at capture. | Fix the profile and capture again. |
| `requirement_profile_coverage_mismatch` | The profile's requirement identifiers are not exactly the plan's. | Map every plan requirement, and no other. |
| `docs_only_profile_has_code_changes` | `risk` is `docs_only` and a changed path is not documentation. | Use a `standard` profile. |
| `unexpected_evaluation_action` | The request names a check that is neither required nor optional, or lists more than 64. | Remove the entry. |

## What is not built

- **Commands on Linux or Windows.** Not built. The engine refuses with `unsupported_command_host`.
  No backlog task covers another sandbox yet.
- **A sandbox for hostile code.** Not built. The adversarial suite for isolation is planned as
  BRC-064.
- **Sanitizer and benchmark checks.** Planned, not built. A profile can require them, and they then
  block as `unsupported`. Benchmark adapters are BRC-045; sanitizer tooling is part of BRC-039.
- **Approvals on the command line.** Not built. The library can issue an approval; no command
  accepts one.
- **Atomic multi-file patches and automatic rollback.** Not built, by design: the engine records
  enough to reconcile and leaves the decision to the operator.
- **Large build trees.** A CMake build tree above the candidate limits yields `unsupported_output`.

**Read next:** [supervision-and-completion.md](supervision-and-completion.md) for how a workflow
chains these actions and decides completion, [authority-and-policy.md](authority-and-policy.md) for
grants and scopes, and [skills-and-agents.md](skills-and-agents.md) for the instructions given to
the reasoning backend.
