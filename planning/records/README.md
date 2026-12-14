# Evidence records

**Who this is for:** A reviewer who wants to know what backs a task's status, and an engineer who
has finished a task and must write the record that closes it.

This document explains the files in `planning/records/`: what an evidence record is, why it is
never rewritten, how to read one, and how to write a new one. It ends with an index of every
record. After reading it you can find the record for a task, judge what it proves, and add a
record that the backlog can point to.

## Terms

| Term | Meaning |
|---|---|
| Backlog | The file [../tasks.json](../tasks.json): every task of the project with its status. [../README.md](../README.md) explains it. |
| Task | One unit of work, `BRC-nnn`. |
| Action | A numbered step of a task, `BRC-nnn-Ann`. A record often says "A01" and "A02" for short. |
| Acceptance criterion | One observable check that a task must pass. |
| Evidence record | A Markdown file in this folder that states what was run for a task or milestone, on which source, and what came back. "Record" for short. |
| Closeout record | The evidence record that accepts a milestone's exit criteria and admits the next milestone. |
| Candidate | The exact state of the source that the checks ran against. |
| Fingerprint | One SHA-256 value that identifies a set of files. It lets a reader confirm that a check ran on the source the record claims. |

## What a record is, and why it is never rewritten

A status in the backlog is a claim: "every acceptance criterion of this task passed". The record
is the proof behind the claim. It names the commands that were run, their results, the source
they ran against, the failures on the way, and what was not checked.

A record describes **what was true when it was written**. That makes three rules necessary:

1. **A record is never rewritten.** If the text of a record could change later, nobody could tell
   whether a result was observed or adjusted. A correction or a new attempt goes into a new
   record, or into a dated addition at the end of the old one.
2. **A record can name things that have moved.** Files are renamed, commands change, a document
   is replaced by another, a log under `/private/tmp` is gone. The record stays as it is. A
   broken name in a record is not a defect of the record.
3. **A record proves its own scope and no more.** A check on one host says nothing about another
   host. A check with a scripted backend says nothing about a live model.

For this reason `eng/check-docs.sh` does not check the links and command names inside
`BRC-*.md` and `M*-CLOSEOUT.md`. It checks this README.

## The files

| File name | What it is |
|---|---|
| `BRC-017.md` | The record for one task, BRC-017. |
| `BRC-005-073.md` | One record for several tasks that were closed together: BRC-005 **and** BRC-073. The numbers are a list, not a range. |
| `M1-CLOSEOUT.md` | The closeout record of milestone M1. |
| `README.md` | This document. |

The backlog points at records, not the other way round. Each task that is `implemented` or
`verified` has an `evidence` list with the path of its record. Find the record of a task:

```console
$ jq -r '.tasks[] | select(.id == "BRC-022") | .evidence[]' planning/tasks.json
planning/records/BRC-021-022.md
```

Find the tasks that one record covers:

```console
$ jq -r '.tasks[] | select(.evidence == ["planning/records/BRC-024-025-027.md"]) | "\(.id)  \(.status)  \(.title)"' planning/tasks.json
BRC-024  verified  Implement bounded diagnosis and repair cycles
BRC-025  verified  Implement independent review and finding disposition
BRC-027  verified  Implement cancellation, deadlines and terminal-state reconciliation
```

[../VALIDATION.md](../VALIDATION.md) shows the same link for every task, next to the task's
acceptance criteria.

## How to read a record

Records written for milestone M0 are short and organised by task. Later records follow the
sections of the template. Either way, look for six things, in this order.

### 1. The outcome line

The first paragraph says what was decided, when, and on which machine. This is the start of
`BRC-017.md`:

```text
# BRC-017 · Deterministic scripted reasoning backend

Verified locally on 2026-11-06 on macOS 27.0.1 arm64 / Rust 1.96.0.

- Actions: BRC-017-A01 and BRC-017-A02.
- Requirements: BR-08, BR-16 and BR-22, within this task's offline response/typed-proposal scope.
- Dependencies: BRC-004 typed protocol and BRC-067 foundation acceptance, both verified.
- Admission: [M1 closeout](M1-CLOSEOUT.md).
- Git base: f2557d2529c581d0789cd1c6c0cd18021ccf3ee6.
- Candidate input SHA-256: 03269079840f56f3c4e1d3c3b6712124ff5cd7abc15c68122e41636a1de60d00 over 79 files.
- Outcome: verified; M2 remains in progress.
```

Read the words exactly. "Verified locally" means the checks ran on that one machine; no hosted CI
run and no other operating system is covered. A record can also say "implemented, not verified":
`BRC-030-031.md` does, and the backlog status of those two tasks is `implemented`.

### 2. The identity of the source

"Git base" is the commit the work started from. "Candidate input SHA-256 ... over 79 files" is
the fingerprint of the files the checks ran against. The records compute it this way: sort the
relative paths of the input files; for each file feed the path, one NUL byte and the file's own
SHA-256 into one running SHA-256. Each record states which files are its inputs. The later
records use the Cargo files, `rust-toolchain.toml`, the Makefile, the schema files, the
non-Markdown files under `src`, `examples` and `tests`, and the Markdown files under
`examples/skills`.

The fingerprint answers one question: is the code in front of you the code that was checked? If
the files have changed since, the record still proves what it proved then, and it proves nothing
about the change.

### 3. Changes and rationale

What was built and why, with links to the source files. This is the part most likely to name
files that have moved since.

### 4. Executed checks

A table with one row per acceptance criterion or check: what was done and what came back. These
are two rows of the table in `BRC-017.md`:

```text
| Acceptance/check | Procedure | Actual result |
|---|---|---|
…
| Targeted native tests | cargo test --locked --offline --test m2_reasoning | Exit 0: 8 tests passed |
| Full repository validation | make check outside conflicting enclosing sandbox | Exit 0: format, warnings-denied Clippy, locked offline all-target build, 5 unit tests, 51 integration tests, 1 compile-fail doctest and storage recovery/corruption probe |
```

Compare this table with the task's acceptance criteria in
[../VALIDATION.md](../VALIDATION.md). A criterion with no row is not proven by the record. The
numbers (5 unit tests, 51 integration tests) describe the test suite on that date; the suite has
grown since.

### 5. Review, failed attempts and limits

What a review found, which attempts failed before the passing one, and what the checks do not
cover. Failed attempts are kept on purpose: they show that a check can fail. The limits tell you
what you must not conclude. `BRC-017.md` says that its scripted repair "is not an observed build
failure or successful repair"; that proof belongs to later tasks.

### 6. The completion decision

The last section states the status that follows from the evidence and which tasks may start
next. This is the decision in `BRC-030-031.md`, where the answer is "not yet":

```text
BRC-030/031 and their actions are implemented, not verified. Their A02 live acceptance remains unexecuted.
…
```

### When a record names something you cannot find

| The record names | What it is | Where to look today |
|---|---|---|
| `docs/DECISIONS.md` | The architecture decisions | [../../docs/decisions.md](../../docs/decisions.md) |
| `docs/AUTHORITY.md` | The authority contract | [../../docs/engine/authority-and-policy.md](../../docs/engine/authority-and-policy.md) |
| Another `docs/NAME.md` in capitals | A description of one part of the engine | The index in [../../docs/engine/README.md](../../docs/engine/README.md) |
| A log under `/private/tmp/` | A temporary log of a check run | Nowhere. Temporary logs are not kept; the result stated in the record is what remains |
| A count such as "73 tasks, 148 actions" | The size of the backlog on that date | [../VALIDATION.md](../VALIDATION.md) has today's counts |
| A source or test file that is not there | A file that was moved or split after the record was written | Search `src/` and `tests/` for the function or test name the record mentions |

## How to write a new record

Write the record after the checks have run and before the status changes in the backlog.

1. Copy the template to this folder and name the copy after the task:

   ```bash
   cp templates/task-execution-record.md planning/records/BRC-075.md
   ```

   For two tasks closed together use both numbers: `BRC-075-076.md`. For a milestone use
   `M3-CLOSEOUT.md`.
2. Fill in the header from facts: task and action identifiers, requirement identifiers, the
   records of the dependencies, the commit and fingerprint of the source, the toolchain, and the
   outcome.
3. Fill in "Executed checks" with one row per acceptance criterion. Write the command as it was
   typed and the result as it was printed, with the exit status. Do not write a result before the
   command has run.
4. Write down every check that failed, could not run, or was skipped, with the reason. A check
   that could not run is recorded as not run. It is never recorded as passed.
5. Write the limits: hosts not tested, inputs that were synthetic, behaviour that a later task
   must prove.
6. Write the completion decision: `verified` when every criterion has a passing row,
   `implemented` when something is built and a criterion is still open.
7. Keep secrets out. No credential, token or private data goes into a record or into a log it
   links to.
8. Add the record's path to the task's `evidence` list in `tasks.json`, change the statuses, and
   regenerate the views. [../README.md](../README.md) has that procedure.
9. Add one row for the record to the index below.

[../../templates/README.md](../../templates/README.md) shows a filled-in example of a template.

A record that was closed is not edited again. To add a later result, append a section with the
date as its heading and leave the text above it unchanged.

## What can go wrong

The generator `eng/gen-planning-views.py` checks the link between the backlog and the records
each time it runs. These are its real messages.

| What you see | Cause | What to do |
|---|---|---|
| `x   BRC-035: is verified but names no evidence record` (exit 2) | A task was set to `verified` in `tasks.json` and has no `evidence` list | Write the record first, then add its path |
| `x   BRC-075: evidence 'docs/notes/kit-cli.md' is not a Markdown file under planning/records/` (exit 2) | The `evidence` path points outside this folder | Move the record here and correct the path |
| `warning: planning/tasks.json names evidence file planning/records/BRC-075.md, which does not exist` | The backlog names a record that is not on disk | Write the record, or correct the file name |
| A record contradicts the current code | The code changed after the record was written | The record is not wrong. If the task's criteria no longer hold, that is a new defect: record it in a new record and correct the status in the backlog |
| A record has no row for an acceptance criterion | The criterion was not checked, or was checked and not written down | Treat it as unproven. Run the check and add a dated section |
| You want to fix a typo or a broken link in an old record | Records are never rewritten | Leave it. Add a dated note at the end if a reader could be misled |

## Index of records

One row per file. "Date" is the date the record states for its outcome. The status of each task
today is in [../VALIDATION.md](../VALIDATION.md).

| File | Covers | Date | What it records |
|---|---|---|---|
| [BRC-001.md](BRC-001.md) | BRC-001 | 2026-10-31 | The local host and toolchain inventory, and the provisional choice of Rust for the core and the CLI. |
| [BRC-002-003.md](BRC-002-003.md) | BRC-002, BRC-003 | 2026-10-31 | The trust boundaries and the grant contract, with a table-driven test; the first library and CLI skeleton with its build and test commands. |
| [BRC-004-006.md](BRC-004-006.md) | BRC-004, BRC-006 | 2026-10-31 | The typed records and the versioned machine protocol; the process supervision experiment and the table of what the host can isolate. |
| [BRC-005-073.md](BRC-005-073.md) | BRC-005, BRC-073 | 2026-10-31 | The storage experiment that kills a writer at seven points and checks recovery; the `make check` entry point and the CI configuration. |
| [BRC-067.md](BRC-067.md) | BRC-067, milestone M0 | 2026-10-31 | The closeout of M0: the foundation decisions accepted from the experiments, their limits, and the admission of M1. |
| [BRC-007-010.md](BRC-007-010.md) | BRC-007, BRC-010 | 2026-10-31 | Parsing and structural validation of the project Blueprint; read-only inventory of a target repository. |
| [BRC-008-011.md](BRC-008-011.md) | BRC-008, BRC-011 | 2026-11-01 | Semantic validation of a workflow and its plan; capture of immutable snapshots of the source and the configuration. |
| [BRC-009-012-013.md](BRC-009-012-013.md) | BRC-009, BRC-012, BRC-013 | 2026-11-06 | Central policy evaluation and approval binding; isolated workspaces for each run; the immutable evidence store. |
| [BRC-014-068.md](BRC-014-068.md) | BRC-014, BRC-068 | 2026-11-06 | The action journal and recovery after a restart; the versioned skill package contract and its validation. |
| [BRC-015-016.md](BRC-015-016.md) | BRC-015, BRC-016 | 2026-11-06 | The supervised command executor; revision-checked patch proposals and their application. |
| [M1-CLOSEOUT.md](M1-CLOSEOUT.md) | Milestone M1 | 2026-11-06 | The closeout of M1: each exit criterion with the evidence that meets it, and the admission of M2. |
| [BRC-017.md](BRC-017.md) | BRC-017 | 2026-11-06 | The deterministic scripted reasoning backend and its replay fixtures. |
| [BRC-021-022.md](BRC-021-022.md) | BRC-021, BRC-022 | 2026-11-06 | The build and test adapters for Rust projects (Cargo) and C++ projects (CMake and CTest), run on real fixtures. |
| [BRC-023-069.md](BRC-023-069.md) | BRC-023, BRC-069 | 2026-11-06 | Frozen verification profiles and the evaluation of check evidence; loading and selection of skills with a reproducible context. |
| [BRC-018.md](BRC-018.md) | BRC-018 | 2026-11-06 | Structured feature specifications with acceptance criteria. |
| [BRC-019-070.md](BRC-019-070.md) | BRC-019, BRC-070 | 2026-11-07 | Dependency task plans and their revisions; the first five engineering skill packages. |
| [BRC-020.md](BRC-020.md) | BRC-020 | 2026-11-07 | The single-worker workflow supervisor: task selection, gates, retries, ownership and crash recovery. |
| [BRC-024-025-027.md](BRC-024-025-027.md) | BRC-024, BRC-025, BRC-027 | 2026-11-07 | Bounded diagnosis and repair cycles; independent review and the disposition of findings; cancellation and deadlines. |
| [BRC-026-028.md](BRC-026-028.md) | BRC-026, BRC-028 | 2026-11-07 | Verified completion and export; the complete offline feature loops on the C++ and the Rust fixture. |
| [M2-CLOSEOUT.md](M2-CLOSEOUT.md) | Milestone M2 | 2026-11-07 | The closeout of M2 and the admission of M3. |
| [BRC-029.md](BRC-029.md) | BRC-029 | 2026-11-07 | The provider-neutral contract for streamed events and tool calls. |
| [BRC-032-033.md](BRC-032-033.md) | BRC-032, BRC-033 | 2026-11-07 | Model routing and run budgets; bounded context selection. |
| [BRC-034.md](BRC-034.md) | BRC-034 | 2026-11-07 | Credentials owned by the transport, and the policy for data leaving the machine. |
| [BRC-030-031.md](BRC-030-031.md) | BRC-030, BRC-031 | 2026-11-07 | The GPT and Claude API adapters. Implemented and checked locally; **not verified**: the live test against a real account has not run. |
| [BRC-074.md](BRC-074.md) | BRC-074 | Stated in the record | The record for BRC-074: the consolidation of the C++ kit, the Rust kit and the engine into one repository. |

**Read next:** [../README.md](../README.md) for the backlog and the procedure that closes a task,
[../VALIDATION.md](../VALIDATION.md) for every task's acceptance criteria next to its record, and
[../../templates/README.md](../../templates/README.md) for the templates.
