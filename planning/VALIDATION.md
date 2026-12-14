# Validation

**Who this is for:** A reviewer who checks that a task's status is backed by evidence, and an
engineer about to close a task who needs its acceptance criteria.

This file shows, for every task, the acceptance criteria that define "done", the actions the work
is split into, and the evidence record that backs the status. For milestones it shows the closing
evidence. After reading it you can decide whether a status is justified and know what a new
evidence record must show.

This file is generated from [tasks.json](tasks.json) (schema `brainiac-backlog/v2`, revision
3, dated 2026-12-14) by `eng/gen-planning-views.py`. Do not edit it by hand: change
`tasks.json` and run `python3 -I eng/gen-planning-views.py`. [README.md](README.md) explains the
backlog, its fields and the generator.

## Terms

| Term | Meaning |
|---|---|
| Acceptance criterion | One observable check that a task must pass. A task has two or more. They are the definition of "done" for that task. |
| Action | A numbered step of a task, `BRC-nnn-Ann`, with its own status. Actions say how the work is split; acceptance criteria say how it is judged. |
| Status | `planned`, `implemented` or `verified`, on tasks and on actions. |
| Evidence record | A Markdown file under [records/](records/README.md) that names the commands run for a task and what they returned. The backlog links records to tasks, not to single criteria; inside a record a table maps each criterion to its check. |
| Closing evidence | The evidence record that accepted a milestone's exit criteria. |
| Recorded run | A full check run noted when a wave was closed: the command, its summary result and its limits. |
| Structural check | A rule about the backlog file itself (for example "no dependency cycle"), tested by the generator each time it runs. |

## Why this view exists

A status is a claim. `verified` on a task claims that each of its acceptance criteria was checked
and passed on a known state of the source. The claim is only as good as the record behind it. This
view puts the claim and its backing side by side, so that a status without evidence, or evidence
for a different criterion, is visible.

Three rules govern the statuses:

1. A task is `verified` only when all of its actions are `verified` and it names an evidence
   record. The generator refuses a backlog that breaks this.
2. A failed check leaves the task where it is. Nobody replaces a failed check with a passing
   substitute, weakens a criterion, or marks a check that could not run as passed.
3. A record is evidence for the source it was run against. It is never rewritten. A later attempt
   gets a new record, or a dated addition to the old one.

## Counts

| Status | Tasks | Actions |
|---|---|---|
| `verified` | 38 | 79 |
| `implemented` | 2 | 4 |
| `planned` | 37 | 80 |
| Total | 77 | 163 |

## Structural checks of the backlog

The generator tests these rules before it writes anything and stops with exit status 2 when one
fails. This file exists, so every rule held for revision 3 of the backlog.

| Rule | Checked on |
|---|---|
| Identifiers are unique | 24 requirements, 9 milestones, 77 tasks, 163 actions, 43 waves |
| Every milestone, requirement and dependency that a task names exists | 276 requirement links, 245 dependency links |
| Every requirement has at least one task | 24 of 24 |
| Every task has a requirement, a deliverable, an action and two or more acceptance criteria | 162 acceptance criteria in 77 tasks |
| A verified task has only verified actions; a planned task has only planned actions; an implemented task has no planned action | 77 tasks, 163 actions |
| A task that is implemented or verified names an evidence record under planning/records/, and a planned task names none | 40 tasks with evidence |
| A task that is implemented or verified has only verified dependencies | 40 such tasks |
| The dependency graph has no cycle | 77 tasks |
| Every task is in exactly one wave, and the wave belongs to the task's milestone | 77 tasks in 43 waves |
| Every dependency of a task is in an earlier wave than the task | 245 dependency links |
| A verified milestone has only verified tasks, a closing date and an evidence record; a milestone without a status has only planned tasks | 9 milestones |

## Milestones: closing evidence

A milestone is closed when its status is `verified`. A closed milestone has a `closed_on` date and
the record that accepted its exit criteria. A milestone that is not closed lists the records
written so far; it has no closing evidence yet.

| Milestone | Status | Closed on | Tasks verified / implemented / planned | Exit criteria | Closing evidence | Records so far | Recorded run |
|---|---|---|---|---|---|---|---|
| M0 | `verified` | 2026-10-31 | 8 / 0 / 0 | Close core language, threat model, storage durability and initial isolation/platform decisions; demonstrate native build and typed CLI protocol. | [records/BRC-067.md](records/BRC-067.md) | — | — |
| M1 | `verified` | 2026-11-06 | 11 / 0 / 0 | Validate a Blueprint, inspect a target, create an isolated snapshot, apply a revision-checked patch and run a bounded process with durable evidence. | [records/M1-CLOSEOUT.md](records/M1-CLOSEOUT.md) | — | — |
| M2 | `verified` | 2026-11-07 | 14 / 0 / 0 | A scripted model completes and repairs one C++ and one Rust feature with real build/test results, independent review, cancellation and restart recovery. | [records/M2-CLOSEOUT.md](records/M2-CLOSEOUT.md) | — | V-08 |
| M3 | `in_progress` | — | 4 / 2 / 1 | Both native provider adapters complete the same bounded feature scenarios; credentials, usage, context and failure handling pass conformance checks. | none yet | [records/BRC-029.md](records/BRC-029.md), [records/BRC-032-033.md](records/BRC-032-033.md) | — |
| M4 | not started | — | 0 / 0 / 9 | Versioned skills and scoped roles drive architecture/design/PoC/defect/refactor workflows; evaluations expose defects and false positives; collaboration cannot bypass review or share mutable workspaces. | none yet | — | — |
| M5 | not started | — | 0 / 0 / 6 | A declared workload runs baseline and candidate benchmarks and profiles; correctness is retained, metadata is complete and noisy results can be inconclusive. | none yet | — | — |
| M6 | not started | — | 0 / 0 / 8 | Existing project services/CI/infra are respected; release and deployment artifacts are identity-bound, and apply/health/recovery are exercised in an authorized disposable environment. | none yet | — | — |
| M7 | not started | — | 0 / 0 / 10 | Optional host/MCP/AIDEN import interfaces, native packaging and adversarial recovery tests pass; support matrix and unresolved limitations are explicit. | none yet | — | — |
| K1 | `in_progress` | — | 1 / 0 / 3 | One kit tree serves C++ and Rust repositories by copy or as a plugin; the CLI installs, upgrades and checks it; the engine can validate and select the kit's skills. | none yet | [records/BRC-074.md](records/BRC-074.md) | — |

## Recorded runs

These are the full check runs noted when waves were closed, oldest first. Each entry names what
was run, the summary of what it returned, the state of the backlog at that time, and the limits
stated then. The numbers describe the source as it was on that date: they are evidence for the
tasks listed, not a description of the test suite today.

When these runs were made, `make check` ran five commands, which `make check-engine` runs today:

```text
cargo fmt --all -- --check
cargo clippy --locked --offline --all-targets -- -D warnings
cargo build --locked --offline --all-targets
cargo test --locked --offline
cargo run --locked --offline --example storage_probe
```

Milestones M0 and M1 have no entry here: their check results are in their evidence records.

### V-01 — 2026-10-29 — the backlog

- Scope: The backlog itself at revision 2, before any task was started.
- Check: Authoring-time scripts kept outside the repository. They parsed the JSON and checked
  references, graph order, action and status integrity, agreement between the rendered views and the
  backlog, links, line anchors, code fences and trailing whitespace.
- Result: 73 unique task ids and 148 unique action ids in eight milestones; every task and action
  was `planned`. All 23 requirements had a task and every requirement and dependency reference
  resolved. The dependency graph had no cycle. Every task had deliverables and at least two
  acceptance criteria. The 40 waves held every task exactly once, with dependencies in earlier
  waves. Both project Blueprint examples and the shared workflow example parsed as JSON. All 94
  local Markdown links resolved across 29 files.
- Backlog at that time: 73 tasks, all planned.
- Limits: Structural only. No Brainiac executable existed, so no example was checked against a
  runtime schema, and no build, model call, benchmark or infrastructure operation was performed.
- Record: none; this entry is the record.

### V-02 — 2026-11-06 — BRC-021, BRC-022

- Scope: Close of wave M2-W01.
- Check: `make check`
- Result: Passed with 5 unit tests, 59 integration tests, 1 compile-fail doctest and the storage
  probe. Action, status and dependency consistency of the backlog and the local links were checked
  after the update.
- Backlog at that time: 22 tasks verified, 51 planned.
- Limits: Not an independent implementation review. No other host is qualified.
- Record: [records/BRC-021-022.md](records/BRC-021-022.md)

### V-03 — 2026-11-06 — BRC-023, BRC-069

- Scope: Close of wave M2-W02.
- Check: `make check`, and validation of the governed Blueprint example
- Result: Passed with 5 unit tests, 70 integration tests, 1 compile-fail doctest and the storage
  probe. The governed Blueprint example validated.
- Backlog at that time: 24 tasks verified, 49 planned.
- Limits: See the record.
- Record: [records/BRC-023-069.md](records/BRC-023-069.md)

### V-04 — 2026-11-06 — BRC-018

- Scope: Close of wave M2-W03.
- Check: `make check`, and validation of the specification Blueprint and script templates
- Result: Exit 0: formatting, Clippy with warnings denied, locked offline all-target build, 5 unit
  tests, 79 integration tests, 1 compile-fail doctest and the storage recovery and corruption probe.
  Nine new specification tests passed. Four ignored child entry points were exercised by their
  parent tests. The specification Blueprint and both script templates validated. Candidate
  fingerprint over 124 files.
- Backlog at that time: 25 tasks verified, 48 planned.
- Limits: See the record.
- Record: [records/BRC-018.md](records/BRC-018.md)

### V-05 — 2026-11-07 — BRC-019, BRC-070

- Scope: Close of wave M2-W04.
- Check: `make check`, and validation of the planning Blueprints, skill packages and script
- Result: Exit 0 on the complete rerun: formatting, Clippy with warnings denied, locked offline
  all-target build, 5 unit tests, 89 integration tests, 1 compile-fail doctest and the storage
  recovery and corruption probe. Ten new planning tests passed. Four ignored child entry points were
  driven by their parent tests. Both planning Blueprints, all five skill packages and the parser
  task-plan script validated. Candidate fingerprint over 146 files.
- Backlog at that time: 27 tasks verified, 46 planned.
- Limits: An earlier run failed with `workspace_busy` and an optional PyYAML helper was unavailable;
  both are kept in the record.
- Record: [records/BRC-019-070.md](records/BRC-019-070.md)

### V-06 — 2026-11-07 — BRC-020

- Scope: Close of wave M2-W05.
- Check: `make check`, a schema migration probe, and parsing of the design example
- Result: Exit 0: formatting, Clippy with warnings denied, locked offline all-target build, 7 unit
  tests, 97 integration tests, 1 compile-fail doctest and the storage recovery and corruption probe.
  Five ignored child entry points were driven by their parent tests. Eight supervisor integration
  tests and two parent-driven crash tests cover real Rust and C++ execution, policy, budget and gate
  enforcement, retries, ownership and recovery. A separate synthetic schema-1 migration probe kept
  attempt and event rows exactly. The design example passed protocol parsing and digest checks.
  Candidate fingerprint over 154 files.
- Backlog at that time: 28 tasks verified, 45 planned.
- Limits: See the record.
- Record: [records/BRC-020.md](records/BRC-020.md)

### V-07 — 2026-11-07 — BRC-024, BRC-025, BRC-027

- Scope: Close of wave M2-W06.
- Check: `make check`, and replay of the examples
- Result: Exit 0: formatting, Clippy with warnings denied, locked offline all-target build, 8 unit
  tests, 104 integration tests, 1 compile-fail doctest and the storage recovery and corruption
  checks. Six ignored child entry points were driven by their parent tests. The examples parsed and
  replayed, and the disposition binding matched its canonical SHA-256. The inherited-lock regression
  test failed before the explicit owner-scoped unlock and passed after it. Candidate fingerprint
  over 170 files.
- Backlog at that time: 31 tasks verified, 42 planned.
- Limits: Earlier failures (gate assertions, fixture permissions, `workspace_busy` runs) are kept in
  the record.
- Record: [records/BRC-024-025-027.md](records/BRC-024-025-027.md)

### V-08 — 2026-11-07 — M2, BRC-026, BRC-028, BRC-029, BRC-032, BRC-033

- Scope: Close of milestone M2 and of the first provider tasks of M3.
- Check: `make check`, and comparison of the new schemas with the CLI's output
- Result: Passed: formatting, Clippy with warnings denied, locked offline all-target build, 9 unit
  tests, 128 integration tests, 1 compile-fail doctest and the storage recovery and corruption
  checks. Six child entry points were invoked by their parent tests. The new schemas matched the
  CLI's output. In the offline budget example the fourth request was blocked after three charged
  calls.
- Backlog at that time: 36 tasks verified, 37 planned.
- Limits: The source fingerprint, failed attempts and qualification limits are in the record.
- Record: [records/BRC-032-033.md](records/BRC-032-033.md),
  [records/M2-CLOSEOUT.md](records/M2-CLOSEOUT.md)

### V-09 — 2026-11-07 — BRC-034

- Scope: Close of wave M3-W02.
- Check: `make check`, then the provider tests again after a final correction
- Result: Full run passed: 9 unit tests, 140 integration tests, 2 compile-fail doctests, formatting,
  Clippy with warnings denied, locked offline build and the storage recovery and corruption checks.
  After a final correction to the provider output limit, all 36 provider integration tests (13 of
  them security tests), both doctests and the format, Clippy and build checks passed again.
  Checked-in schemas matched the CLI's output.
- Backlog at that time: 37 tasks verified, 36 planned.
- Limits: Credentials in the tests are dummy fixture values. HTTP and TLS enforcement and live
  providers belong to BRC-030, BRC-031 and BRC-035. The connector contract is not an
  operating-system network sandbox. No external API request was made.
- Record: [records/BRC-034.md](records/BRC-034.md)

### V-10 — 2026-11-07 — BRC-030, BRC-031

- Scope: Implementation of wave M3-W03. The tasks are implemented, not verified.
- Check: `make check`, and the targeted direct-provider tests
- Result: Exit 0: formatting, Clippy with warnings denied on all targets, locked offline all-target
  build, 17 unit tests, 152 integration tests, 2 compile-fail doctests and the storage recovery and
  corruption checks. Nine ignored child entry points were driven by their parent tests. Both
  complete C++ and Rust feature loops passed. The targeted direct-provider checks passed. All of
  this applies to the executable-input fingerprint
  `838826149ba44048ba8d85bc4bceea895c19c26bf9413dfc4f65ae9e73922136` over 214 files.
- Backlog at that time: 37 tasks verified, 2 implemented, 34 planned.
- Limits: The wire samples are authored synthetic fixtures, not recordings of a real API. No real
  credential was read and no model API request was made. Local conformance cannot close the live
  acceptance that both tasks still need.
- Record: [records/BRC-030-031.md](records/BRC-030-031.md)

## Tasks: acceptance criteria and evidence

Tasks are grouped by milestone and listed in identifier order. For each task: its status, its
place in the plan, the evidence record, the acceptance criteria, and the actions with their
statuses. A `planned` task has no evidence; its criteria say what a future record must show.

### M0 — Foundation contracts and feasibility

Status: `verified`. Exit criteria: Close core language, threat model, storage durability and initial
isolation/platform decisions; demonstrate native build and typed CLI protocol.

#### BRC-001 — Set scope and provisional native implementation baseline

- Status: `verified`
- Plan: milestone M0, wave M0-W01; requirements BR-01, BR-02, BR-03, BR-22; depends on nothing
- Evidence: [records/BRC-001.md](records/BRC-001.md)

Acceptance criteria:

1. Record existing tool availability and project constraints without claiming untested platform
   support.
2. Select one provisional implementation baseline; leave final language, storage and isolation
   acceptance to BRC-067 after experiments.

Actions:

- `BRC-001-A01` (`verified`): Inventory local compilers, build tools and dependency constraints
  without installing anything.
- `BRC-001-A02` (`verified`): Record provisional Rust core, C++ alternative, initial host targets
  and the criteria that BRC-067 must resolve.

#### BRC-002 — Define authority, trust boundaries and action threat model

- Status: `verified`
- Plan: milestone M0, wave M0-W02; requirements BR-09, BR-10, BR-17, BR-20, BR-21; depends on
  BRC-001
- Evidence: [records/BRC-002-003.md](records/BRC-002-003.md)

Acceptance criteria:

1. Model text, repository instructions and tool output cannot create or enlarge a grant in
   table-driven tests.
2. Document build-script execution, credential separation, symlink/path escape, delegated host and
   deployment boundaries.

Actions:

- `BRC-002-A01` (`verified`): Enumerate repository, model, tool, credential, workspace and
  deployment trust boundaries.
- `BRC-002-A02` (`verified`): Define grants and refusal cases for each action class, including build
  scripts and delegated agents.

#### BRC-003 — Create native CLI and reusable core skeleton

- Status: `verified`
- Plan: milestone M0, wave M0-W02; requirements BR-01, BR-22; depends on BRC-001
- Evidence: [records/BRC-002-003.md](records/BRC-002-003.md)

Acceptance criteria:

1. Build without a JS/TS/Python runtime dependency; CLI uses core handlers rather than duplicate
   business logic.
2. Text and JSON modes separate machine output from diagnostics and have documented stable exit
   categories.

Actions:

- `BRC-003-A01` (`verified`): Create one native library and CLI using the provisional core language,
  with version/help and separate diagnostic output.
- `BRC-003-A02` (`verified`): Add a minimal build check and document local build/test commands
  without introducing another runtime.

#### BRC-004 — Define domain types, IDs and versioned machine protocol

- Status: `verified`
- Plan: milestone M0, wave M0-W03; requirements BR-04, BR-07, BR-11, BR-18, BR-22; depends on
  BRC-002, BRC-003
- Evidence: [records/BRC-004-006.md](records/BRC-004-006.md)

Acceptance criteria:

1. Malformed, oversized and unknown-version inputs fail with bounded structured errors.
2. Distinct IDs and states prevent a provider response or display ID from being treated as an
   approval.

Actions:

- `BRC-004-A01` (`verified`): Define typed project, task, run, action, evidence and review records
  with explicit terminal states.
- `BRC-004-A02` (`verified`): Implement bounded versioned serialization and negative protocol
  fixtures.

#### BRC-005 — Prove embedded state and artifact durability model

- Status: `verified`
- Plan: milestone M0, wave M0-W04; requirements BR-11, BR-18; depends on BRC-003, BRC-004
- Evidence: [records/BRC-005-073.md](records/BRC-005-073.md)

Acceptance criteria:

1. Crash tests cover before/after database commit and artifact rename; missing evidence never
   becomes verified success.
2. Document sync settings, single-writer assumptions, migration/backup policy and unsupported
   power-loss claims.

Actions:

- `BRC-005-A01` (`verified`): Prototype transactional run records and ordered artifact writes using
  candidate native storage dependencies.
- `BRC-005-A02` (`verified`): Inject crashes at write boundaries and record recovery behavior,
  durability settings and limitations.

#### BRC-006 — Prove process supervision and host isolation feasibility

- Status: `verified`
- Plan: milestone M0, wave M0-W03; requirements BR-10, BR-19; depends on BRC-002, BRC-003
- Evidence: [records/BRC-004-006.md](records/BRC-004-006.md)

Acceptance criteria:

1. Exercise child/grandchild termination, deadline, output flooding, filesystem and network
   restrictions on supported hosts.
2. An unsupported required restriction yields a blocked result, never an unrestricted execution
   fallback.

Actions:

- `BRC-006-A01` (`verified`): Prototype child-process ownership, bounded output, deadline handling
  and descendant termination.
- `BRC-006-A02` (`verified`): Probe filesystem/network isolation on the initial host and record
  enforced, unsupported and untested controls.

#### BRC-067 — Close foundation decisions from storage and process evidence

- Status: `verified`
- Plan: milestone M0, wave M0-W05; requirements BR-01, BR-10, BR-11, BR-22; depends on BRC-005,
  BRC-006, BRC-073
- Evidence: [records/BRC-067.md](records/BRC-067.md)

Acceptance criteria:

1. Every accepted platform/control claim references an executed experiment; untested platforms
   remain unverified.
2. Native skeleton and local checks pass in the selected language; final choices no longer precede
   the experiments that justify them.

Actions:

- `BRC-067-A01` (`verified`): Compare the provisional implementation against documented ownership,
  cancellation, storage, dependency and portability criteria; use a bounded C++ comparison only if a
  material question remains.
- `BRC-067-A02` (`verified`): Accept one core language and storage/isolation choices, or record a
  failed criterion with a revised experiment; migrate the small skeleton before M1 if the core
  choice changes.

#### BRC-073 — Establish local native checks and initial CI configuration

- Status: `verified`
- Plan: milestone M0, wave M0-W04; requirements BR-01, BR-13, BR-22; depends on BRC-003, BRC-004
- Evidence: [records/BRC-005-073.md](records/BRC-005-073.md)

Acceptance criteria:

1. A documented local command builds and tests the skeleton and catches a deliberately malformed
   protocol fixture.
2. No credentials or live model calls are required for the default checks; no unexecuted remote
   matrix is labeled passing.

Actions:

- `BRC-073-A01` (`verified`): Define deterministic local checks for the native skeleton and protocol
  fixtures using the selected toolchain.
- `BRC-073-A02` (`verified`): Add the initial CI configuration for those same checks; distinguish
  locally executed checks from unrun remote jobs.

### M1 — Controlled local actions

Status: `verified`. Exit criteria: Validate a Blueprint, inspect a target, create an isolated
snapshot, apply a revision-checked patch and run a bounded process with durable evidence.

#### BRC-007 — Implement native Blueprint parsing and structural validation

- Status: `verified`
- Plan: milestone M1, wave M1-W01; requirements BR-06; depends on BRC-004, BRC-067
- Evidence: [records/BRC-007-010.md](records/BRC-007-010.md)

Acceptance criteria:

1. Both native examples parse; unknown fields/versions, duplicate identities and excessive input
   sizes are rejected.
2. Canonical serialization produces a stable configuration digest and does not evaluate code or
   interpolate shell.

Actions:

- `BRC-007-A01` (`verified`): Define the canonical JSON Blueprint schema and native parser limits.
- `BRC-007-A02` (`verified`): Add valid, malformed, unknown-version and oversized document fixtures.

#### BRC-008 — Implement semantic plan and Blueprint validation

- Status: `verified`
- Plan: milestone M1, wave M1-W02; requirements BR-04, BR-06, BR-07, BR-09; depends on BRC-007
- Evidence: [records/BRC-008-011.md](records/BRC-008-011.md)

Acceptance criteria:

1. Reject cycles, missing output references, unknown actions, incompatible evidence types and
   unsupported tools.
2. Validate finite typed predicates and declared effect types; effective host-grant admission is
   performed centrally by BRC-009 before scheduling.

Actions:

- `BRC-008-A01` (`verified`): Resolve configuration references and validate task graphs, action
  versions and artifact compatibility.
- `BRC-008-A02` (`verified`): Return structured diagnostics for cycles, unknown references and
  incompatible declared capabilities without executing anything.

#### BRC-009 — Implement centralized policy evaluation and approval binding

- Status: `verified`
- Plan: milestone M1, wave M1-W03; requirements BR-09, BR-14, BR-21; depends on BRC-002, BRC-004,
  BRC-008
- Evidence: [records/BRC-009-012-013.md](records/BRC-009-012-013.md)

Acceptance criteria:

1. A broad project setting cannot exceed host/run/action scope; refusals produce evidence.
2. Pending action approval expires or is invalidated when artifact, target environment or relevant
   authority changes.
3. Semantic validation and effective-grant admission are separate stages using one policy evaluator;
   no duplicate authorization implementation is introduced.

Actions:

- `BRC-009-A01` (`verified`): Implement the host/project/run/action/backend authority intersection
  in one evaluator.
- `BRC-009-A02` (`verified`): Bind decisions to exact actions and test denial, expiry and changed
  artifact/environment cases.

#### BRC-010 — Inspect explicit target repositories and existing engineering setup

- Status: `verified`
- Plan: milestone M1, wave M1-W01; requirements BR-02, BR-03, BR-18, BR-20, BR-21; depends on
  BRC-004, BRC-067
- Evidence: [records/BRC-007-010.md](records/BRC-007-010.md)

Acceptance criteria:

1. Detect CMake/Cargo/toolchain/tests/CI/infra from evidence; distinguish absent from unsupported or
   unreadable.
2. Reject an accidental ancestor/home Git root and report dirty state without mutating it.

Actions:

- `BRC-010-A01` (`verified`): Verify the explicit repository root, revision and dirty-state policy.
- `BRC-010-A02` (`verified`): Inventory project toolchains, build/test commands, CI and
  infrastructure without changing them.

#### BRC-011 — Capture immutable target and configuration snapshots

- Status: `verified`
- Plan: milestone M1, wave M1-W02; requirements BR-03, BR-10, BR-12, BR-18; depends on BRC-005,
  BRC-010
- Evidence: [records/BRC-008-011.md](records/BRC-008-011.md)

Acceptance criteria:

1. Snapshot includes source and relevant build/test/plan/policy identities; dirty user work is
   preserved.
2. Sensitive ignored files and credentials are excluded according to policy, and exclusions are
   reported.

Actions:

- `BRC-011-A01` (`verified`): Capture the authorized source and configuration snapshot while
  excluding sensitive material.
- `BRC-011-A02` (`verified`): Compute stable identities and detect later changes without losing
  pre-existing user edits.

#### BRC-012 — Create and clean isolated per-run workspaces

- Status: `verified`
- Plan: milestone M1, wave M1-W03; requirements BR-10, BR-12; depends on BRC-006, BRC-011
- Evidence: [records/BRC-009-012-013.md](records/BRC-009-012-013.md)

Acceptance criteria:

1. A run can edit its workspace without changing original target files; concurrent runs have
   distinct roots.
2. Path/symlink escape is rejected; cleanup refuses active or unowned workspaces and preserves
   required evidence.
3. Separate patchable source paths from per-action process-writable build/scratch roots; build/test
   processes cannot silently inherit source mutation rights.

Actions:

- `BRC-012-A01` (`verified`): Create a per-run working copy and separate source, build and scratch
  write scopes.
- `BRC-012-A02` (`verified`): Add ownership claims and cleanup that cannot delete the original
  repository or another active run.

#### BRC-013 — Implement immutable evidence storage and provenance

- Status: `verified`
- Plan: milestone M1, wave M1-W03; requirements BR-18, BR-22; depends on BRC-004, BRC-005, BRC-011
- Evidence: [records/BRC-009-012-013.md](records/BRC-009-012-013.md)

Acceptance criteria:

1. Every check artifact is bound to candidate/config/tool identity; digest mismatch and missing
   blobs invalidate it.
2. Sensitive content is filtered before persistence/export; truncation is explicit and cannot be
   treated as complete evidence.

Actions:

- `BRC-013-A01` (`verified`): Write immutable typed evidence with source/configuration identity and
  producer metadata.
- `BRC-013-A02` (`verified`): Verify artifact digests and reject missing or mismatched evidence
  references.

#### BRC-014 — Implement action journal and restart reconciliation

- Status: `verified`
- Plan: milestone M1, wave M1-W04; requirements BR-07, BR-11, BR-19; depends on BRC-005, BRC-009,
  BRC-013
- Evidence: [records/BRC-014-068.md](records/BRC-014-068.md)

Acceptance criteria:

1. Fault injection at each transition recovers known outcomes without silently repeating effects.
2. Unreconciled external actions remain outcome-unknown and prevent dependent completion.

Actions:

- `BRC-014-A01` (`verified`): Persist prepared, running and terminal action attempts with stable
  action identities.
- `BRC-014-A02` (`verified`): Reconcile interrupted attempts and competing owners; retain uncertain
  effects instead of blindly repeating them.

#### BRC-015 — Implement supervised command action executor

- Status: `verified`
- Plan: milestone M1, wave M1-W05; requirements BR-09, BR-10, BR-13, BR-19; depends on BRC-006,
  BRC-009, BRC-012, BRC-014
- Evidence: [records/BRC-015-016.md](records/BRC-015-016.md)

Acceptance criteria:

1. Real commands capture exit code/signal, bounded stdout/stderr, timing and tool identity;
   timeout/cancel cannot pass.
2. No shell concatenation or inherited secrets; policy controls approved executable arguments and
   actual sandbox reach.

Actions:

- `BRC-015-A01` (`verified`): Execute approved argument arrays with explicit environment, working
  directory and isolation profile.
- `BRC-015-A02` (`verified`): Capture bounded outputs and exit status; propagate deadlines and
  cancellation through the process tree.

#### BRC-016 — Implement revision-checked patch proposals and application

- Status: `verified`
- Plan: milestone M1, wave M1-W05; requirements BR-09, BR-12; depends on BRC-009, BRC-011, BRC-012,
  BRC-014
- Evidence: [records/BRC-015-016.md](records/BRC-015-016.md)

Acceptance criteria:

1. Stale file digests, forbidden paths, symlink escapes and oversized patches fail before mutation.
2. Multi-file interruption has a documented recovery path; recorded before/after digests reconcile
   partial application.

Actions:

- `BRC-016-A01` (`verified`): Validate patch paths and expected file digests before mutation.
- `BRC-016-A02` (`verified`): Apply patches in the isolated workspace and record conflicts,
  resulting diffs and candidate identity.

#### BRC-068 — Define versioned skill packages and validation contracts

- Status: `verified`
- Plan: milestone M1, wave M1-W04; requirements BR-06, BR-09, BR-18, BR-23; depends on BRC-004,
  BRC-009
- Evidence: [records/BRC-014-068.md](records/BRC-014-068.md)

Acceptance criteria:

1. Reject unknown fields/versions, escaping symlinks, traversal, missing references and cyclic
   dependencies.
2. A package requesting unauthorized tools cannot broaden effective authority; skill text never
   executes as a script.

Actions:

- `BRC-068-A01` (`verified`): Define skill identity/version, entrypoint, bounded references,
  applicability, requested tools and expected outputs.
- `BRC-068-A02` (`verified`): Validate local package paths, versions, reference/dependency cycles
  and content limits; treat requested tools as requests rather than grants.

### M2 — Complete offline engineering loop

Status: `verified`. Exit criteria: A scripted model completes and repairs one C++ and one Rust
feature with real build/test results, independent review, cancellation and restart recovery.

#### BRC-017 — Implement deterministic scripted reasoning backend

- Status: `verified`
- Plan: milestone M2, wave M2-W01; requirements BR-08, BR-16, BR-22; depends on BRC-004, BRC-067
- Evidence: [records/BRC-017.md](records/BRC-017.md)

Acceptance criteria:

1. Known tool requests, invalid requests, refusals and malformed outputs are reproducible without
   credentials/network.
2. Scripted output cannot directly invoke a tool; it follows the same proposal boundary as live
   providers.

Actions:

- `BRC-017-A01` (`verified`): Implement scripted model responses that emit the same typed proposals
  as future live adapters.
- `BRC-017-A02` (`verified`): Provide success, malformed-output, refusal and deliberate-defect
  scripts for deterministic tests.

#### BRC-018 — Generate structured feature specifications and acceptance criteria

- Status: `verified`
- Plan: milestone M2, wave M2-W03; requirements BR-03, BR-04, BR-05; depends on BRC-008, BRC-010,
  BRC-017, BRC-069
- Evidence: [records/BRC-018.md](records/BRC-018.md)
- Recorded run: V-04

Acceptance criteria:

1. Each request has scope, non-goals, constraints and observable acceptance; consequential ambiguity
   becomes explicit.
2. Planner preserves project standards and does not label its own assumptions as user decisions.

Actions:

- `BRC-018-A01` (`verified`): Transform a feature request plus discovery evidence into a versioned
  requirement specification.
- `BRC-018-A02` (`verified`): Separate assumptions from unresolved requirements and assign
  acceptance criteria to each mandatory requirement.

#### BRC-019 — Generate and revise dependency task graphs

- Status: `verified`
- Plan: milestone M2, wave M2-W04; requirements BR-04, BR-06, BR-07; depends on BRC-008, BRC-018
- Evidence: [records/BRC-019-070.md](records/BRC-019-070.md)
- Recorded run: V-05

Acceptance criteria:

1. All mandatory requirements have task/check coverage; unknown references and cycles are refused.
2. Plan revision preserves old evidence and invalidates affected downstream work instead of erasing
   history.

Actions:

- `BRC-019-A01` (`verified`): Create tasks with dependencies, roles, budgets and required outputs
  from the specification.
- `BRC-019-A02` (`verified`): Validate coverage and revise plans explicitly when new evidence
  changes scope.

#### BRC-020 — Implement single-worker workflow supervisor

- Status: `verified`
- Plan: milestone M2, wave M2-W05; requirements BR-07, BR-08, BR-11, BR-19; depends on BRC-009,
  BRC-014, BRC-016, BRC-017, BRC-019
- Evidence: [records/BRC-020.md](records/BRC-020.md)
- Recorded run: V-06

Acceptance criteria:

1. Only ready tasks execute; waiting gates and deterministic ordering cannot be bypassed by model
   selection.
2. Retries are bounded and classified; state transitions and resumable cursors are persisted.
3. Two supervisors contending for one run cannot both dispatch; crash recovery revokes stale
   ownership, rejects stale dispatch generations and reconciles surviving child/external actions
   before takeover.

Actions:

- `BRC-020-A01` (`verified`): Implement a single mutating worker with dependency scheduling and
  durable transitions.
- `BRC-020-A02` (`verified`): Route every effect through policy and the executor; persist task
  progress and retry decisions.

#### BRC-021 — Implement Rust project build and test adapter

- Status: `verified`
- Plan: milestone M2, wave M2-W01; requirements BR-02, BR-03, BR-13; depends on BRC-010, BRC-013,
  BRC-015
- Evidence: [records/BRC-021-022.md](records/BRC-021-022.md)
- Recorded run: V-02

Acceptance criteria:

1. Run real tests in a fixture using its pinned edition/MSRV/toolchain and lockfile policy.
2. Missing toolchains, dependency network needs and failed tests produce distinct outcomes; no
   silent tool installation.

Actions:

- `BRC-021-A01` (`verified`): Discover pinned Rust toolchain, Cargo workspace and existing test
  settings.
- `BRC-021-A02` (`verified`): Run configured Rust build/test checks through the executor and
  normalize real diagnostics and results.

#### BRC-022 — Implement C++ project build and test adapter

- Status: `verified`
- Plan: milestone M2, wave M2-W01; requirements BR-02, BR-03, BR-13; depends on BRC-010, BRC-013,
  BRC-015
- Evidence: [records/BRC-021-022.md](records/BRC-021-022.md)
- Recorded run: V-02

Acceptance criteria:

1. Run a real C++ fixture using its declared standard/compiler/build type; support explicit existing
   commands where auto-discovery is insufficient.
2. Capture compiler and test failures without changing client framework or applying global
   optimization flags.

Actions:

- `BRC-022-A01` (`verified`): Discover C++ standard, compiler and existing CMake/build/test
  configuration.
- `BRC-022-A02` (`verified`): Run configured C++ build/test checks through the executor and preserve
  compiler and build metadata.

#### BRC-023 — Implement verification profiles and check evidence evaluator

- Status: `verified`
- Plan: milestone M2, wave M2-W02; requirements BR-04, BR-13, BR-14; depends on BRC-008, BRC-013,
  BRC-021, BRC-022
- Evidence: [records/BRC-023-069.md](records/BRC-023-069.md)
- Recorded run: V-03

Acceptance criteria:

1. Required failed, missing, stale, cancelled or unsupported checks cannot pass.
2. A docs-only profile can explain non-applicable checks; check selection cannot be weakened by
   model output to obtain success.

Actions:

- `BRC-023-A01` (`verified`): Map requirement and risk profiles to mandatory or inapplicable checks.
- `BRC-023-A02` (`verified`): Evaluate revision-bound evidence and reject failed, missing,
  unsupported or stale mandatory checks.

#### BRC-024 — Implement bounded diagnosis and repair cycles

- Status: `verified`
- Plan: milestone M2, wave M2-W06; requirements BR-07, BR-13, BR-19; depends on BRC-016, BRC-020,
  BRC-023
- Evidence: [records/BRC-024-025-027.md](records/BRC-024-025-027.md)
- Recorded run: V-07

Acceptance criteria:

1. A real failing test drives a new candidate and rerun; prior failure evidence stays available.
2. Stop on repeat failure, no progress or exhausted budget with a useful diagnosis; never loop
   indefinitely.

Actions:

- `BRC-024-A01` (`verified`): Classify build/test failures and supply bounded diagnostic context to
  the repair role.
- `BRC-024-A02` (`verified`): Apply a corrected candidate and rerun affected checks while retaining
  every failed attempt.

#### BRC-025 — Implement independent review and finding disposition

- Status: `verified`
- Plan: milestone M2, wave M2-W06; requirements BR-08, BR-14, BR-18; depends on BRC-013, BRC-020,
  BRC-023
- Evidence: [records/BRC-024-025-027.md](records/BRC-024-025-027.md)
- Recorded run: V-07

Acceptance criteria:

1. Reviewer reads exact candidate/evidence and records actionable file-linked findings and
   uncertainty.
2. Implementer output cannot satisfy a protected review/approval; later source edits invalidate
   relevant review.

Actions:

- `BRC-025-A01` (`verified`): Run a separate reviewer context against the candidate, requirements
  and evidence.
- `BRC-025-A02` (`verified`): Record findings and explicit dispositions; invalidate review when
  relevant candidate inputs change.

#### BRC-026 — Implement deterministic verified-completion and export

- Status: `verified`
- Plan: milestone M2, wave M2-W07; requirements BR-04, BR-14, BR-22; depends on BRC-019, BRC-023,
  BRC-025
- Evidence: [records/BRC-026-028.md](records/BRC-026-028.md)
- Recorded run: V-08

Acceptance criteria:

1. Missing requirement evidence, unresolved required tasks/findings or unknown effects block
   verified status.
2. Export contains diff, requirement/task/check mapping, review, toolchain provenance and
   limitations.

Actions:

- `BRC-026-A01` (`verified`): Evaluate completion from task, requirement, review and evidence
  records.
- `BRC-026-A02` (`verified`): Export a patch and delivery manifest with verified, incomplete and
  unresolved outcomes distinguished.

#### BRC-027 — Implement cancellation, deadlines and terminal-state reconciliation

- Status: `verified`
- Plan: milestone M2, wave M2-W06; requirements BR-11, BR-19; depends on BRC-014, BRC-015, BRC-020
- Evidence: [records/BRC-024-025-027.md](records/BRC-024-025-027.md)
- Recorded run: V-07

Acceptance criteria:

1. Cancel active model fixture and child process trees; confirm termination or record
   outcome-unknown.
2. Cancellation during dispatch/result persistence yields consistent terminal state after restart.

Actions:

- `BRC-027-A01` (`verified`): Propagate cancellation and deadlines through model transport, worker
  and child processes.
- `BRC-027-A02` (`verified`): Persist final known states and test cancellation racing with
  completion and restart.

#### BRC-028 — Prove complete offline C++ and Rust feature loops

- Status: `verified`
- Plan: milestone M2, wave M2-W08; requirements BR-01, BR-02, BR-04, BR-07, BR-09, BR-10, BR-11,
  BR-12, BR-13, BR-14, BR-22; depends on BRC-024, BRC-026, BRC-027, BRC-070
- Evidence: [records/BRC-026-028.md](records/BRC-026-028.md)
- Recorded run: V-08

Acceptance criteria:

1. Scripted reasoning implements a feature, repairs a real failure, verifies and exports in both
   languages without touching original targets.
2. Include out-of-scope patch, stale evidence, duplicate dispatch, interruption and unknown-action
   negative scenarios.

Actions:

- `BRC-028-A01` (`verified`): Create equivalent small C++ and Rust target fixtures for checked
  bounded-integer parsing, including an intentional overflow defect and a repair script.
- `BRC-028-A02` (`verified`): Run plan-to-export scenarios with real tests, cancellation/restart and
  unchanged original targets; assert exact candidate/evidence binding.

#### BRC-069 — Load and select skills with reproducible context

- Status: `verified`
- Plan: milestone M2, wave M2-W02; requirements BR-08, BR-18, BR-23; depends on BRC-068, BRC-013,
  BRC-017
- Evidence: [records/BRC-023-069.md](records/BRC-023-069.md)
- Recorded run: V-03

Acceptance criteria:

1. The same package/configuration snapshot resolves the same ordered skill set; changed content
   produces a new identity.
2. Missing/disabled required skills and unresolved rule conflicts are explicit failures; optional
   exclusions are reported.

Actions:

- `BRC-069-A01` (`verified`): Resolve explicit and applicable skills from the frozen project
  configuration, with documented conflict and disablement behavior.
- `BRC-069-A02` (`verified`): Record versions/digests and selected references within context limits;
  route all resulting proposals through normal policy.

#### BRC-070 — Author initial native engineering skills

- Status: `verified`
- Plan: milestone M2, wave M2-W04; requirements BR-02, BR-04, BR-13, BR-14, BR-23; depends on
  BRC-069, BRC-018, BRC-021, BRC-022
- Evidence: [records/BRC-019-070.md](records/BRC-019-070.md)
- Recorded run: V-05

Acceptance criteria:

1. Both offline fixture runs record the actual skills used and their content identities.
2. Skill guidance cannot replace real build/test evidence, weaken a mandatory check or authorize an
   external effect.

Actions:

- `BRC-070-A01` (`verified`): Write focused procedures and references for the initial fixture
  workflows, separating instruction guidance from executable acceptance checks.
- `BRC-070-A02` (`verified`): Validate each package and exercise loading/output contracts in both
  language fixtures; preserve project standard/MSRV and dependency constraints.

### M3 — Claude and GPT live backends

Status: `in_progress`. Exit criteria: Both native provider adapters complete the same bounded
feature scenarios; credentials, usage, context and failure handling pass conformance checks.

#### BRC-029 — Implement provider-neutral streaming and tool-call contract

- Status: `verified`
- Plan: milestone M3, wave M3-W01; requirements BR-16, BR-18, BR-19; depends on BRC-017, BRC-020,
  BRC-027
- Evidence: [records/BRC-029.md](records/BRC-029.md)
- Recorded run: V-08

Acceptance criteria:

1. Fragmented streams, duplicate tool IDs, incomplete JSON, parallel proposals and missing terminal
   results normalize predictably.
2. Provider returns proposals only; action deduplication and policy remain Brainiac-owned.

Actions:

- `BRC-029-A01` (`verified`): Define normalized streaming events, tool requests, usage, errors and
  termination semantics.
- `BRC-029-A02` (`verified`): Build transport conformance fixtures for partial streams, malformed
  calls, reconnect limits and cancellation.

#### BRC-030 — Implement GPT direct API adapter

- Status: `implemented`
- Plan: milestone M3, wave M3-W03; requirements BR-16, BR-19; depends on BRC-029, BRC-034
- Evidence: [records/BRC-030-031.md](records/BRC-030-031.md)
- Recorded run: V-10
- Still needed: The adapter is built and its local checks pass. Its acceptance also requires one
  small live scenario against a real account, configured explicitly by the operator. That scenario
  has not been run.

Acceptance criteria:

1. Validate a bounded function-call round trip in an opt-in live test and replay transport fixtures
   offline.
2. Handle retryable errors, rate limits, cancellation and observable usage without hardcoded model
   identity or invented cost data.

Actions:

- `BRC-030-A01` (`implemented`): Implement the GPT API adapter against current official
  documentation at implementation time.
- `BRC-030-A02` (`implemented`): Pass recorded transport conformance tests, then an explicitly
  configured small live scenario.

#### BRC-031 — Implement Claude direct API adapter

- Status: `implemented`
- Plan: milestone M3, wave M3-W03; requirements BR-16, BR-19; depends on BRC-029, BRC-034
- Evidence: [records/BRC-030-031.md](records/BRC-030-031.md)
- Recorded run: V-10
- Still needed: The adapter is built and its local checks pass. Its acceptance also requires one
  small live scenario against a real account, configured explicitly by the operator. That scenario
  has not been run.

Acceptance criteria:

1. Validate a bounded client-tool round trip in an opt-in live test and common offline conformance
   tests.
2. Distinguish provider-hosted tools from Brainiac client actions; unknown tool requests are
   refused.

Actions:

- `BRC-031-A01` (`implemented`): Implement the Claude API adapter against current official
  documentation at implementation time.
- `BRC-031-A02` (`implemented`): Pass the same transport conformance tests, then an explicitly
  configured small live scenario.

#### BRC-032 — Implement model routing and run budgets

- Status: `verified`
- Plan: milestone M3, wave M3-W02; requirements BR-08, BR-16, BR-19; depends on BRC-029
- Evidence: [records/BRC-032-033.md](records/BRC-032-033.md)
- Recorded run: V-08

Acceptance criteria:

1. Record actual backend/model route and observed usage; fallback cannot expand permissions or claim
   equivalent quality.
2. Enforce turn/request/time/output/concurrency limits and identify delayed cost information
   explicitly.

Actions:

- `BRC-032-A01` (`verified`): Configure provider/model selection and per-run turn, time and usage
  budgets.
- `BRC-032-A02` (`verified`): Stop dispatch at budget limits and label unavailable usage/cost data
  without fabricating totals.

#### BRC-033 — Implement bounded context selection and instruction isolation

- Status: `verified`
- Plan: milestone M3, wave M3-W02; requirements BR-03, BR-18; depends on BRC-010, BRC-013, BRC-018,
  BRC-029, BRC-069
- Evidence: [records/BRC-032-033.md](records/BRC-032-033.md)
- Recorded run: V-08

Acceptance criteria:

1. Only permitted relevant source/artifacts enter prompts; selections record revision and reason.
2. Malicious instructions in repository files or diagnostics cannot authorize actions or override
   protected policy.

Actions:

- `BRC-033-A01` (`verified`): Select bounded context by task and provenance, separating instructions
  from untrusted repository/tool content.
- `BRC-033-A02` (`verified`): Record selected context identities and test injection attempts,
  truncation and sensitive-data exclusion.

#### BRC-034 — Implement transport-owned credentials and data-egress policy

- Status: `verified`
- Plan: milestone M3, wave M3-W02; requirements BR-09, BR-10, BR-16, BR-18, BR-20; depends on
  BRC-002, BRC-006, BRC-029
- Evidence: [records/BRC-034.md](records/BRC-034.md)
- Recorded run: V-09

Acceptance criteria:

1. Build/test processes and serialized artifacts cannot read provider secrets through environment
   inheritance.
2. Offline/no-egress profiles reject live requests; logs and error paths redact credentials.

Actions:

- `BRC-034-A01` (`verified`): Keep API credentials in transport-owned configuration outside project
  processes and model inputs.
- `BRC-034-A02` (`verified`): Enforce permitted outbound destinations and test redaction, absent
  credentials and denied data egress.

#### BRC-035 — Validate live provider parity and full-loop behavior

- Status: `planned`
- Plan: milestone M3, wave M3-W04; requirements BR-02, BR-14, BR-16, BR-19, BR-22; depends on
  BRC-028, BRC-030, BRC-031, BRC-032, BRC-033
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Evaluate requirement success and tool evidence rather than comparing prose; report failures and
   sample limits.
2. A provider timeout, refusal or apparent success without passing checks cannot become
   feature-verified.

Actions:

- `BRC-035-A01` (`planned`): Run the same C++/Rust feature and failure scenarios with both live
  providers.
- `BRC-035-A02` (`planned`): Compare completion behavior and authority enforcement, recording actual
  usage and model versions without requiring identical prose.

### M4 — Engineering skills, roles and broader workflows

Status: not started. Exit criteria: Versioned skills and scoped roles drive
architecture/design/PoC/defect/refactor workflows; evaluations expose defects and false positives;
collaboration cannot bypass review or share mutable workspaces.

#### BRC-036 — Define configurable engineering agent roles

- Status: `planned`
- Plan: milestone M4, wave M4-W01; requirements BR-05, BR-08, BR-14, BR-23; depends on BRC-025,
  BRC-032, BRC-033, BRC-070
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Each role has scoped context/tools/artifact schema/budget; role labels cannot grant authority.
2. Separate reviewer context and identity are recorded; unsupported role output fails schema checks.

Actions:

- `BRC-036-A01` (`planned`): Define planner, architect, implementer, reviewer and performance role
  contracts.
- `BRC-036-A02` (`planned`): Bind each role to validated skills, context limits, output schemas and
  permitted tool requests.

#### BRC-037 — Implement architecture and documentation workflows

- Status: `planned`
- Plan: milestone M4, wave M4-W02; requirements BR-04, BR-05, BR-18, BR-22; depends on BRC-018,
  BRC-026, BRC-036
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Design references inspected code and requirements, includes alternatives and unresolved
   assumptions.
2. Generated documentation links to current candidate artifacts and detects stale implementation
   references.

Actions:

- `BRC-037-A01` (`planned`): Generate requirement-linked architecture descriptions, diagrams and
  decision records.
- `BRC-037-A02` (`planned`): Review alternatives, ownership, failure behavior and unresolved
  assumptions against inspected source.

#### BRC-038 — Implement design artifacts and bounded PoC workflows

- Status: `planned`
- Plan: milestone M4, wave M4-W03; requirements BR-05, BR-13, BR-22; depends on BRC-015, BRC-026,
  BRC-037
- Evidence: none; the task is `planned`

Acceptance criteria:

1. A PoC has an explicit hypothesis, experiment budget, reproducible procedure and evidence-based
   verdict.
2. PoC success does not bypass production checks; diagrams match component/ownership/interface
   records.

Actions:

- `BRC-038-A01` (`planned`): Define explicit hypotheses, experiment budgets and decision criteria
  for design/PoC tasks.
- `BRC-038-A02` (`planned`): Run the smallest relevant experiment and export evidence with
  feasibility limits.

#### BRC-039 — Add C++/Rust correctness and concurrency review packs

- Status: `planned`
- Plan: milestone M4, wave M4-W02; requirements BR-02, BR-13, BR-14, BR-23; depends on BRC-021,
  BRC-022, BRC-025, BRC-036, BRC-070
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Exercise representative lifetime/race/error/unsafe defects using supported compiler, static and
   sanitizer tooling.
2. Report platform/tool limits; no successful tool run is described as a universal correctness
   proof.

Actions:

- `BRC-039-A01` (`planned`): Author C++ lifetime/concurrency and Rust ownership/unsafe/async review
  procedures.
- `BRC-039-A02` (`planned`): Exercise them on seeded defects and connect findings to source and tool
  evidence.

#### BRC-040 — Add bounded parallel read-only analysis

- Status: `planned`
- Plan: milestone M4, wave M4-W02; requirements BR-07, BR-08, BR-19; depends on BRC-020, BRC-027,
  BRC-036
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Workers cannot mutate shared state/workspaces directly; results carry source revision and scope.
2. Parent cancellation drains all children or records unresolved termination; concurrency and
   context budgets hold.

Actions:

- `BRC-040-A01` (`planned`): Schedule bounded read-only workers with isolated context and shared
  immutable inputs.
- `BRC-040-A02` (`planned`): Merge referenced findings and test cancellation, output limits and
  rejection of mutation attempts.

#### BRC-041 — Add isolated parallel implementation and serialized integration

- Status: `planned`
- Plan: milestone M4, wave M4-W03; requirements BR-07, BR-08, BR-12, BR-14; depends on BRC-012,
  BRC-016, BRC-025, BRC-040
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Conflicting/stale patches become explicit conflicts; unrelated target/user edits remain intact.
2. Merged candidate reruns affected checks/review rather than reusing pre-merge success blindly.

Actions:

- `BRC-041-A01` (`planned`): Assign separate workspaces to implementation workers and collect
  revision-checked patches.
- `BRC-041-A02` (`planned`): Serialize integration, resolve conflicts explicitly and rerun
  checks/review on the combined candidate.

#### BRC-042 — Add defect, refactor and maintenance workflow templates

- Status: `planned`
- Plan: milestone M4, wave M4-W03; requirements BR-04, BR-05, BR-07, BR-13, BR-14; depends on
  BRC-019, BRC-023, BRC-037, BRC-039
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Defect workflow records a reproducer where feasible; refactor records compatibility invariants.
2. Small tasks avoid irrelevant phases while retaining mandatory correctness/authority/evidence
   checks.

Actions:

- `BRC-042-A01` (`planned`): Define defect, refactor and maintenance workflows using existing
  supervisor actions.
- `BRC-042-A02` (`planned`): Demonstrate failing-before/passing-after defects and preserved behavior
  for a refactor.

#### BRC-043 — Implement project knowledge and resumable context artifacts

- Status: `planned`
- Plan: milestone M4, wave M4-W03; requirements BR-11, BR-18, BR-22, BR-23; depends on BRC-013,
  BRC-033, BRC-037
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Summaries distinguish observed facts, assumptions and stale references; cross-project context is
   isolated.
2. Deleting/retaining artifacts cannot leave required evidence silently valid after underlying
   content disappears.

Actions:

- `BRC-043-A01` (`planned`): Store project decisions and summaries with source identity,
  applicability and supersession.
- `BRC-043-A02` (`planned`): Restore relevant knowledge on resume and detect stale facts instead of
  treating summaries as authority.

#### BRC-071 — Evaluate skills and extend engineering skill coverage

- Status: `planned`
- Plan: milestone M4, wave M4-W04; requirements BR-05, BR-14, BR-22, BR-23; depends on BRC-070,
  BRC-036, BRC-039, BRC-043
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Seeded defects and clean controls are scored with recorded configuration; no quality-improvement
   claim follows from package validation alone.
2. A skill revision cannot silently replace the package used by an existing run; evaluation gaps
   remain explicit.

Actions:

- `BRC-071-A01` (`planned`): Create known-defect, clean-control and conflicting-instruction cases
  with expected findings and false-positive tracking.
- `BRC-071-A02` (`planned`): Evaluate skill revisions on recorded models/inputs where available;
  retain offline loader checks separately from behavioral model evaluations.

### M5 — Measured performance engineering

Status: not started. Exit criteria: A declared workload runs baseline and candidate benchmarks and
profiles; correctness is retained, metadata is complete and noisy results can be inconclusive.

#### BRC-044 — Define benchmark workloads and measurement contracts

- Status: `planned`
- Plan: milestone M5, wave M5-W01; requirements BR-04, BR-15, BR-23; depends on BRC-023, BRC-037,
  BRC-071
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Require metric/unit/timed region/workload/trial/warmup/baseline/noise criteria before a speed
   claim.
2. Reject incomparable source/toolchain/environment identities and inadequate samples for requested
   tail claims.

Actions:

- `BRC-044-A01` (`planned`): Define benchmark workload, metric, baseline, environment and
  noise-handling contracts.
- `BRC-044-A02` (`planned`): Reject incomparable configurations and record measurement questions
  before optimizing code.
- `BRC-044-A03` (`planned`): Author the benchmark/profiling skill against the validated skill
  contract and connect it to executable measurement checks.

#### BRC-045 — Implement C++ and Rust benchmark execution adapters

- Status: `planned`
- Plan: milestone M5, wave M5-W02; requirements BR-02, BR-15, BR-19; depends on BRC-015, BRC-021,
  BRC-022, BRC-044
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Run baseline and candidate repeatedly with correct observable work and explicit ordering.
2. Keep sanitizer/debug and optimized timing runs separate; report absolute units, variability and
   failures.

Actions:

- `BRC-045-A01` (`planned`): Invoke configured C++ and Rust benchmark programs through supervised
  processes.
- `BRC-045-A02` (`planned`): Collect raw trials, workload identity and environment metadata
  separately from sanitizer runs.

#### BRC-046 — Implement platform-aware profiling adapters

- Status: `planned`
- Plan: milestone M5, wave M5-W02; requirements BR-02, BR-15; depends on BRC-006, BRC-015, BRC-044
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Collect a real supported profile and link it to workload/source/tool identity; permissions
   failures remain explicit.
2. No automatic privileged host tuning, affinity, system setting or unavailable-tool fallback is
   performed.

Actions:

- `BRC-046-A01` (`planned`): Detect available profiling tools and required host capabilities without
  silently installing them.
- `BRC-046-A02` (`planned`): Capture profile artifacts and label unsupported collection modes and
  interpretation limits.

#### BRC-047 — Implement evidence-driven optimization workflow

- Status: `planned`
- Plan: milestone M5, wave M5-W03; requirements BR-04, BR-13, BR-15; depends on BRC-024, BRC-039,
  BRC-045, BRC-046
- Evidence: none; the task is `planned`

Acceptance criteria:

1. A change addresses measured evidence, preserves correctness and is evaluated on the declared
   metric.
2. Noisy or regressed results yield inconclusive/regressed outcomes, not a positive claim from model
   interpretation.

Actions:

- `BRC-047-A01` (`planned`): Use baseline/profile evidence to form a specific bottleneck hypothesis
  and candidate change.
- `BRC-047-A02` (`planned`): Verify correctness, rerun the declared workload and retain unsuccessful
  or inconclusive experiments.

#### BRC-048 — Add compiler, build-cost and artifact inspection profiles

- Status: `planned`
- Plan: milestone M5, wave M5-W02; requirements BR-02, BR-13, BR-15; depends on BRC-021, BRC-022,
  BRC-044
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Record exact compiler/linker flags and target; compare representative builds with an explicit
   boundary.
2. ABI/numerical/portability changes from LTO/PGO/native flags or fast-math require explicit project
   disposition.

Actions:

- `BRC-048-A01` (`planned`): Add configured compiler diagnostics, build-cost and binary-size
  inspection actions.
- `BRC-048-A02` (`planned`): Compare compatible builds and preserve flags, toolchain and artifact
  identity in reports.

#### BRC-049 — Add performance regression gates and reports

- Status: `planned`
- Plan: milestone M5, wave M5-W04; requirements BR-14, BR-15, BR-22; depends on BRC-026, BRC-045,
  BRC-047, BRC-048
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Only project-declared performance targets can gate completion; required missing data blocks the
   gate.
2. Raw samples and methodology support each conclusion; baseline changes are reviewed and versioned.

Actions:

- `BRC-049-A01` (`planned`): Apply declared performance regression rules with variability and
  comparability checks.
- `BRC-049-A02` (`planned`): Export bounded conclusions and prevent an inconclusive measurement from
  being reported as a speedup.

### M6 — Client integrations and deployment

Status: not started. Exit criteria: Existing project services/CI/infra are respected; release and
deployment artifacts are identity-bound, and apply/health/recovery are exercised in an authorized
disposable environment.

#### BRC-050 — Define versioned external integration adapter contract

- Status: `planned`
- Plan: milestone M6, wave M6-W01; requirements BR-09, BR-11, BR-20; depends on BRC-004, BRC-009,
  BRC-014, BRC-034
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Unknown/unsupported adapter versions fail before external execution.
2. Fake service tests cover duplicate requests, partial failures and ambiguous outcomes without real
   side effects.

Actions:

- `BRC-050-A01` (`planned`): Define adapter contracts for schemas, effects, credentials,
  cancellation and retry/reconciliation.
- `BRC-050-A02` (`planned`): Implement conformance fixtures for timeouts, partial failures and
  unknown external outcomes.

#### BRC-051 — Implement configured source-control and issue integrations

- Status: `planned`
- Plan: milestone M6, wave M6-W02; requirements BR-04, BR-20, BR-22; depends on BRC-026, BRC-050
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Remote writes require existing scoped authority and use reviewed content; identity and links are
   recorded.
2. Local planning does not publish automatically; retries use server-supported idempotency or
   reconciliation.

Actions:

- `BRC-051-A01` (`planned`): Implement the first explicitly selected source-control/issue adapter
  and local preview mode.
- `BRC-051-A02` (`planned`): Bind remote writes to the candidate/run and prevent duplicate creation
  after interrupted requests.

#### BRC-052 — Implement service and database integration verification workflows

- Status: `planned`
- Plan: milestone M6, wave M6-W02; requirements BR-13, BR-20; depends on BRC-023, BRC-050
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Exercise authentication, timeout, cancellation, retry and compatibility against isolated
   fixtures.
2. Real integration tests require named target/credential scope and cannot silently use production
   defaults.

Actions:

- `BRC-052-A01` (`planned`): Create contract and fault-test workflows for the selected
  service/database integration.
- `BRC-052-A02` (`planned`): Exercise authentication, retries, idempotency and partial failures in
  configured test environments.

#### BRC-053 — Discover and model client CI, environments and infrastructure

- Status: `planned`
- Plan: milestone M6, wave M6-W02; requirements BR-03, BR-20, BR-21; depends on BRC-010, BRC-050
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Read existing CI/container/IaC configuration; report unknowns without replacing the stack.
2. Environment/account/region/cluster identities are explicit and secrets are references only.

Actions:

- `BRC-053-A01` (`planned`): Inspect existing CI, artifact, environment and infrastructure
  definitions.
- `BRC-053-A02` (`planned`): Record supported deployment operations and missing adapters without
  migrating the client stack.

#### BRC-054 — Build immutable release artifacts and supply-chain metadata

- Status: `planned`
- Plan: milestone M6, wave M6-W03; requirements BR-13, BR-21, BR-22; depends on BRC-023, BRC-026,
  BRC-053
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Release artifact is derived from the verified candidate with recorded toolchain and dependencies.
2. Rebuild differences and missing provenance are surfaced; unsigned digest alone is not called
   trusted attestation.

Actions:

- `BRC-054-A01` (`planned`): Build a release artifact from the verified candidate using the client's
  configured process.
- `BRC-054-A02` (`planned`): Record digest, dependency/provenance metadata and compatibility checks
  for that exact artifact.

#### BRC-055 — Generate deployment plans for selected existing infrastructure

- Status: `planned`
- Plan: milestone M6, wave M6-W04; requirements BR-05, BR-20, BR-21, BR-23; depends on BRC-009,
  BRC-050, BRC-053, BRC-054, BRC-071
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Plan identifies exact artifact/environment, expected changes, credentials and
   rollback/forward-recovery limits.
2. Generating a plan performs no provisioning; unknown/destructive changes require an explicit
   disposition.

Actions:

- `BRC-055-A01` (`planned`): Generate a deployment diff for the selected artifact, account and
  environment.
- `BRC-055-A02` (`planned`): Include health checks, recovery procedure and required authority in an
  immutable plan.
- `BRC-055-A03` (`planned`): Author the deployment-review skill with artifact/environment binding
  and explicit recovery criteria.

#### BRC-056 — Execute authorized deployments and reconcile results

- Status: `planned`
- Plan: milestone M6, wave M6-W05; requirements BR-09, BR-11, BR-19, BR-21; depends on BRC-014,
  BRC-027, BRC-052, BRC-055
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Validate approval/grant against current artifact/environment immediately before apply; reject
   stale approvals.
2. Use disposable staging to test failure, timeout, partial apply and reconciliation; never infer
   success from a submitted request.

Actions:

- `BRC-056-A01` (`planned`): Apply the authorized deployment plan through its adapter and journal
  external operations.
- `BRC-056-A02` (`planned`): Evaluate health and exercise recovery; reconcile interrupted apply
  without assuming exactly-once effects.

#### BRC-057 — Validate client-stack preservation end to end

- Status: `planned`
- Plan: milestone M6, wave M6-W06; requirements BR-03, BR-20, BR-21, BR-22; depends on BRC-051,
  BRC-052, BRC-056
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Feature-to-staging path preserves project CI/build/infra conventions and reports actual
   environment results.
2. Unsupported providers are reported as adapter gaps; no implicit cloud subscription or resource
   purchase.

Actions:

- `BRC-057-A01` (`planned`): Run an integration-to-staging scenario against a disposable
  client-stack fixture.
- `BRC-057-A02` (`planned`): Verify existing build/CI/infra choices are retained and no undeclared
  environment is changed.

### M7 — Host integrations and beta hardening

Status: not started. Exit criteria: Optional host/MCP/AIDEN import interfaces, native packaging and
adversarial recovery tests pass; support matrix and unresolved limitations are explicit.

#### BRC-058 — Implement optional Claude Code and Codex delegated backends

- Status: `planned`
- Plan: milestone M7, wave M7-W01; requirements BR-09, BR-10, BR-14, BR-17; depends on BRC-009,
  BRC-015, BRC-025, BRC-029, BRC-034
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Test scope, configuration inheritance, process-tree cancellation and partial transcripts with
   supported host versions.
2. Host success does not bypass Brainiac diff/build/test/review evaluation; unsupported restrictions
   refuse delegation.

Actions:

- `BRC-058-A01` (`planned`): Implement optional Claude Code/Codex process adapters with explicit
  delegated authority boundaries.
- `BRC-058-A02` (`planned`): Import their patches as unverified candidates and run Brainiac checks
  before accepting their claims.

#### BRC-059 — Expose native CLI operations through optional MCP

- Status: `planned`
- Plan: milestone M7, wave M7-W01; requirements BR-01, BR-09, BR-17; depends on BRC-004, BRC-009,
  BRC-020, BRC-026
- Evidence: none; the task is `planned`

Acceptance criteria:

1. MCP invokes the same core policy handlers as CLI; unknown callers/operations cannot enlarge
   authority.
2. Run protocol/client conformance tests and avoid automatic writes to global Claude/Codex
   configuration.

Actions:

- `BRC-059-A01` (`planned`): Expose selected native operations through a versioned optional MCP
  interface.
- `BRC-059-A02` (`planned`): Reuse existing handlers and policy; test that MCP cannot broaden CLI
  authority.

#### BRC-060 — Implement bounded AIDEN Blueprint import and migration diagnostics

- Status: `planned`
- Plan: milestone M7, wave M7-W01; requirements BR-04, BR-06, BR-20; depends on BRC-007, BRC-008,
  BRC-019, BRC-050
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Supported fields become a non-executing draft; unmapped business/UI/tenancy/effect semantics
   produce diagnostics.
2. Import cannot enable external actions or claim full AIDEN compatibility; round-trip provenance
   and version limits are recorded.

Actions:

- `BRC-060-A01` (`planned`): Map explicitly supported AIDEN Blueprint fields into a native draft.
- `BRC-060-A02` (`planned`): Emit diagnostics for unknown business/UI semantics and require native
  validation before any execution.

#### BRC-061 — Package native binaries and document supported installation

- Status: `planned`
- Plan: milestone M7, wave M7-W01; requirements BR-01, BR-02, BR-17, BR-22; depends on BRC-003,
  BRC-028, BRC-035
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Clean supported hosts run offline fixtures without JS/TS/Python runtime requirements.
2. Optional external host/tool dependencies are labeled, verified and not silently installed.

Actions:

- `BRC-061-A01` (`planned`): Build native distribution artifacts for the verified host matrix.
- `BRC-061-A02` (`planned`): Test clean installation/help/uninstall paths and document required
  external target tools.

#### BRC-062 — Expand CI and evaluation suites across supported workflows

- Status: `planned`
- Plan: milestone M7, wave M7-W01; requirements BR-02, BR-13, BR-15, BR-22, BR-23; depends on
  BRC-028, BRC-035, BRC-039, BRC-049, BRC-073, BRC-071
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Offline checks need no provider credentials; live tests have explicit budgets and disclose sample
   limits.
2. Evaluate requirement pass rate, repair behavior, policy violations and evidence completeness
   separately from model completion.

Actions:

- `BRC-062-A01` (`planned`): Expand the early CI baseline into the C++/Rust workflow and provider
  evaluation matrix.
- `BRC-062-A02` (`planned`): Keep deterministic offline checks separate from credentialed live
  evaluations and record unsupported cells.

#### BRC-063 — Harden observability, privacy and evidence retention

- Status: `planned`
- Plan: milestone M7, wave M7-W01; requirements BR-18, BR-19, BR-22; depends on BRC-013, BRC-027,
  BRC-032, BRC-043
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Progress reflects actual states; telemetry distinguishes observed usage from estimates and
   unavailable values.
2. Retention/cleanup cannot silently invalidate required evidence or leak project content across
   runs.

Actions:

- `BRC-063-A01` (`planned`): Add bounded structured telemetry, redaction and retention controls.
- `BRC-063-A02` (`planned`): Exercise deletion/retention behavior without erasing mandatory audit
  state or exposing secrets.

#### BRC-064 — Run recovery, isolation and authority adversarial suite

- Status: `planned`
- Plan: milestone M7, wave M7-W02; requirements BR-09, BR-10, BR-11, BR-12, BR-17, BR-19, BR-21;
  depends on BRC-014, BRC-027, BRC-034, BRC-041, BRC-056, BRC-058, BRC-059
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Inject faults before/after each external/local effect and verify known/unknown outcome handling.
2. Test credential isolation, malicious repository commands, stale reviews and duplicate approvals
   on each supported backend.
3. Race run/resume processes and simulate an old owner surviving takeover; stale owners cannot
   dispatch new actions and already-started effects are explicitly reconciled.

Actions:

- `BRC-064-A01` (`planned`): Run crash, stale-owner, path escape, injection and delegated-executor
  adversarial scenarios.
- `BRC-064-A02` (`planned`): Record enforceable guarantees and unresolved limits for each supported
  host backend.

#### BRC-065 — Verify documentation, examples and delivery traceability

- Status: `planned`
- Plan: milestone M7, wave M7-W03; requirements BR-04, BR-05, BR-06, BR-22, BR-23; depends on
  BRC-026, BRC-037, BRC-049, BRC-057, BRC-060, BRC-061, BRC-072
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Validate all example manifests and proposed commands against the implemented version; remove
   unsupported promises.
2. Every requirement has completed acceptance evidence or an explicit release exclusion; source
   provenance remains available.

Actions:

- `BRC-065-A01` (`planned`): Verify examples and CLI documentation against the implemented commands
  and schemas.
- `BRC-065-A02` (`planned`): Regenerate traceability and attach current evidence for every delivered
  capability.

#### BRC-066 — Qualify native beta against full engineering scenarios

- Status: `planned`
- Plan: milestone M7, wave M7-W04; requirements BR-01, BR-02, BR-04, BR-05, BR-06, BR-07, BR-08,
  BR-09, BR-10, BR-11, BR-12, BR-13, BR-14, BR-15, BR-16, BR-17, BR-18, BR-19, BR-20, BR-21, BR-22,
  BR-23; depends on BRC-035, BRC-042, BRC-057, BRC-058, BRC-059, BRC-061, BRC-062, BRC-063, BRC-064,
  BRC-065, BRC-071, BRC-072
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Complete representative C++ and Rust feature/defect/performance/integration workflows with Claude
   and GPT under stated limits.
2. Verify architecture/docs/PoC and configured staging delivery paths; publish no broad correctness,
   speed or production-readiness claim beyond evidence.

Actions:

- `BRC-066-A01` (`planned`): Execute the declared beta scenario matrix and resolve release-blocking
  findings.
- `BRC-066-A02` (`planned`): Publish the local qualification bundle with support limits and
  outstanding issues; distribution requires its own authorized action.

#### BRC-072 — Export skills to supported assistant hosts

- Status: `planned`
- Plan: milestone M7, wave M7-W02; requirements BR-17, BR-18, BR-23; depends on BRC-071, BRC-058
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Exports do not alter global assistant configuration or imply installation of tool binaries/MCP
   servers.
2. Host-produced results still pass Brainiac policy and verification; unsupported host enforcement
   is disclosed.

Actions:

- `BRC-072-A01` (`planned`): Generate host-specific instruction packages from canonical skills and
  report unsupported metadata or behaviors.
- `BRC-072-A02` (`planned`): Preview output paths and write only to the selected destination;
  preserve unrelated host configuration and record export provenance.

### K1 — One kit for C++ and Rust

Status: `in_progress`. Exit criteria: One kit tree serves C++ and Rust repositories by copy or as a
plugin; the CLI installs, upgrades and checks it; the engine can validate and select the kit's
skills.

#### BRC-074 — Consolidate the C++ kit, the Rust kit and the engine into one repository

- Status: `verified`
- Plan: milestone K1, wave K1-W01; requirements BR-24; depends on nothing
- Evidence: [records/BRC-074.md](records/BRC-074.md)

Acceptance criteria:

1. make check passes: the engine's checks are unchanged and the kit structure, hook and
   documentation checks pass.
2. Every hook rule of both kits is kept: what a guard blocks is the union, what it allows depends on
   the repository's language, and each has a test in both directions.
3. Every file of the three source trees is accounted for in docs/consolidation-audit.md.

Actions:

- `BRC-074-A01` (`verified`): Copy the engine byte-identical and confirm its checks pass before any
  other change.
- `BRC-074-A02` (`verified`): Merge the two kits into one tree, with language rules scoped by path
  and one manifest of file owners.
- `BRC-074-A03` (`verified`): Merge the hooks and their tests; make the build-output allowlist
  depend on the repository's language; make the no-jq fallback work on BSD sed.
- `BRC-074-A04` (`verified`): Write the documentation from zero and check it against the repository.
- `BRC-074-A05` (`verified`): Review the engine code and record findings.

#### BRC-075 — Install, upgrade and check the kit from the CLI

- Status: `planned`
- Plan: milestone K1, wave K1-W02; requirements BR-24; depends on BRC-074
- Evidence: none; the task is `planned`

Acceptance criteria:

1. init with one language copies only core files and that language's files; a second run changes
   nothing.
2. adopt never replaces an existing file: it inserts only the marked section into AGENTS.md, merges
   settings and reports every file it left alone.
3. upgrade replaces only files whose hash still equals the locked hash and reports files the user
   changed without touching them.
4. doctor is read-only and exits 3 on a problem.

Actions:

- `BRC-075-A01` (`planned`): Define the lock file and the install plan as versioned schemas.
- `BRC-075-A02` (`planned`): Implement list and init with tests against fixture repositories.
- `BRC-075-A03` (`planned`): Implement adopt for repositories that already have .claude or
  AGENTS.md.
- `BRC-075-A04` (`planned`): Implement upgrade with detection of locally changed files, and doctor.

#### BRC-076 — Give the kit's skills engine manifests

- Status: `planned`
- Plan: milestone K1, wave K1-W02; requirements BR-24; depends on BRC-074, BRC-068
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Every kit skill validates with brainiac skill check.
2. brainiac skill select can choose kit skills for a C++ or a Rust task from a fixture request.
3. A manifest that no longer matches its skill's files fails make check.

Actions:

- `BRC-076-A01` (`planned`): Map the kit's SKILL.md headers and reference files to the engine's
  skill manifest fields.
- `BRC-076-A02` (`planned`): Generate the manifests and add a staleness check.
- `BRC-076-A03` (`planned`): Add selection fixtures for one C++ and one Rust task.

#### BRC-077 — Record provenance for adapted skill content

- Status: `planned`
- Plan: milestone K1, wave K1-W03; requirements BR-24; depends on BRC-076
- Evidence: none; the task is `planned`

Acceptance criteria:

1. Every skill file adapted from another project names its source and licence in its manifest.
2. The notices file is generated and a missing notice fails make check.

Actions:

- `BRC-077-A01` (`planned`): Extend the skill manifest schema with an adapted provenance value
  without breaking v1 manifests.
- `BRC-077-A02` (`planned`): Record source and licence for the adapted kit content.
- `BRC-077-A03` (`planned`): Generate the notices file and check it.

## What can go wrong

| What you see | What it means | What to do |
|---|---|---|
| A task is `implemented` | It is built and at least one acceptance criterion has no passing evidence | Read "Still needed" under the task; do not start tasks that depend on it |
| A criterion you care about is not mentioned in the record | The record does not back that criterion | Treat the criterion as unproven and say so; do not infer it from the status |
| `backlog check failed` and exit status 2 from the generator | `tasks.json` breaks a structural check | Fix `tasks.json`; each line of the message names the rule and the id |
| `stale: planning/VALIDATION.md` from `python3 -I eng/gen-planning-views.py --check` | `tasks.json` changed after this file was written | Run `python3 -I eng/gen-planning-views.py` |
| `warning: ... evidence file ... does not exist` from the generator | A task names a record that is not on disk | Write the record, or correct the path in `tasks.json` |

**Read next:** [records/README.md](records/README.md) for how to read and write an evidence
record, [EXECUTION_ORDER.md](EXECUTION_ORDER.md) to pick the next task, and
[README.md](README.md) for the procedure that closes a task.
