# Requirement traceability

**Who this is for:** An engineer or reviewer who needs to know which tasks deliver a product
requirement, how far each requirement and milestone has come, and which evidence record backs a
status.

This file links the three levels of the plan: requirements, milestones and tasks. After reading it
you can start from a requirement and find its tasks and their statuses, start from a milestone and
find its exit criteria and closing evidence, and start from a task and find its requirements and
its evidence record.

This file is generated from [tasks.json](tasks.json) (schema `brainiac-backlog/v2`, revision
3, dated 2026-12-14) by `eng/gen-planning-views.py`. Do not edit it by hand: change
`tasks.json` and run `python3 -I eng/gen-planning-views.py`. [README.md](README.md) explains the
backlog, its fields and the generator.

## Terms

| Term | Meaning |
|---|---|
| Requirement | A statement of what the product must do, with an identifier `BR-nn`. The full text of each one is in [../docs/requirements.md](../docs/requirements.md); the backlog stores the identifier and the title. |
| Task | One unit of work, `BRC-nnn`. A task names the requirements it contributes to. |
| Status | `planned`, `implemented` or `verified`. Only `verified` means that every acceptance criterion of the task has evidence. |
| Milestone | A group of tasks that ends in one demonstrable result (M0 to M7 for the engine, K1 for the kit). |
| Exit criteria | The sentence in the backlog that says what must be demonstrated before a milestone is closed. |
| Evidence record | A Markdown file under [records/](records/README.md), written when a task or milestone was closed. It names the commands that were run and what they returned. |
| Coverage | The fact that at least one task names a requirement. Coverage says who delivers a requirement. It does not say that the requirement works. |

## Why this view exists

A requirement such as "Persistence and recovery" is too large for one task, and a task often
serves several requirements. Without a table that joins them, nobody can answer "is BR-11 done?"
or "what did we promise when we closed M2?" without reading every task.

Read the tables with one rule in mind: **coverage is not proof**. A requirement whose tasks are
all `planned` has a plan and nothing else. A requirement is delivered as far as its tasks are
`verified`, and within the scope that their evidence records state. Every `verified` status in
this backlog rests on checks run locally on the host named in the record; no record qualifies
another host or a hosted CI run.

## Requirement to tasks

One row per requirement. The three task columns split the requirement's tasks by status. A
requirement is fully delivered when the "Implemented" and "Planned" columns are both empty.

| Requirement | Title | Progress | Verified | Implemented | Planned |
|---|---|---|---|---|---|
| BR-01 | Native CLI and reusable core | 5 of 8 verified | BRC-001, BRC-003, BRC-028, BRC-067, BRC-073 | — | BRC-059, BRC-061, BRC-066 |
| BR-02 | C++ and Rust target projects | 6 of 14 verified | BRC-001, BRC-010, BRC-021, BRC-022, BRC-028, BRC-070 | — | BRC-035, BRC-039, BRC-045, BRC-046, BRC-048, BRC-061, BRC-062, BRC-066 |
| BR-03 | Project discovery | 7 of 9 verified | BRC-001, BRC-010, BRC-011, BRC-018, BRC-021, BRC-022, BRC-033 | — | BRC-053, BRC-057 |
| BR-04 | Feature specification and traceability | 8 of 16 verified | BRC-004, BRC-008, BRC-018, BRC-019, BRC-023, BRC-026, BRC-028, BRC-070 | — | BRC-037, BRC-042, BRC-044, BRC-047, BRC-051, BRC-060, BRC-065, BRC-066 |
| BR-05 | Architecture, design, and PoCs | 1 of 9 verified | BRC-018 | — | BRC-036, BRC-037, BRC-038, BRC-042, BRC-055, BRC-065, BRC-066, BRC-071 |
| BR-06 | Declarative Blueprints | 4 of 7 verified | BRC-007, BRC-008, BRC-019, BRC-068 | — | BRC-060, BRC-065, BRC-066 |
| BR-07 | Workflows and scheduling | 7 of 11 verified | BRC-004, BRC-008, BRC-014, BRC-019, BRC-020, BRC-024, BRC-028 | — | BRC-040, BRC-041, BRC-042, BRC-066 |
| BR-08 | Agent roles and collaboration | 5 of 9 verified | BRC-017, BRC-020, BRC-025, BRC-032, BRC-069 | — | BRC-036, BRC-040, BRC-041, BRC-066 |
| BR-09 | Authorized action execution | 8 of 14 verified | BRC-002, BRC-008, BRC-009, BRC-015, BRC-016, BRC-028, BRC-034, BRC-068 | — | BRC-050, BRC-056, BRC-058, BRC-059, BRC-064, BRC-066 |
| BR-10 | Workspace and process isolation | 8 of 11 verified | BRC-002, BRC-006, BRC-011, BRC-012, BRC-015, BRC-028, BRC-034, BRC-067 | — | BRC-058, BRC-064, BRC-066 |
| BR-11 | Persistence and recovery | 7 of 12 verified | BRC-004, BRC-005, BRC-014, BRC-020, BRC-027, BRC-028, BRC-067 | — | BRC-043, BRC-050, BRC-056, BRC-064, BRC-066 |
| BR-12 | Controlled source changes | 4 of 7 verified | BRC-011, BRC-012, BRC-016, BRC-028 | — | BRC-041, BRC-064, BRC-066 |
| BR-13 | Builds, tests, and correctness | 8 of 17 verified | BRC-015, BRC-021, BRC-022, BRC-023, BRC-024, BRC-028, BRC-070, BRC-073 | — | BRC-038, BRC-039, BRC-042, BRC-047, BRC-048, BRC-052, BRC-054, BRC-062, BRC-066 |
| BR-14 | Review and completion | 6 of 15 verified | BRC-009, BRC-023, BRC-025, BRC-026, BRC-028, BRC-070 | — | BRC-035, BRC-036, BRC-039, BRC-041, BRC-042, BRC-049, BRC-058, BRC-066, BRC-071 |
| BR-15 | Benchmarking and profiling | 0 of 8 verified | — | — | BRC-044, BRC-045, BRC-046, BRC-047, BRC-048, BRC-049, BRC-062, BRC-066 |
| BR-16 | Claude and GPT provider adapters | 4 of 8 verified | BRC-017, BRC-029, BRC-032, BRC-034 | BRC-030, BRC-031 | BRC-035, BRC-066 |
| BR-17 | Host integrations | 1 of 7 verified | BRC-002 | — | BRC-058, BRC-059, BRC-061, BRC-064, BRC-066, BRC-072 |
| BR-18 | Context and evidence management | 11 of 16 verified | BRC-004, BRC-005, BRC-010, BRC-011, BRC-013, BRC-025, BRC-029, BRC-033, BRC-034, BRC-068, BRC-069 | — | BRC-037, BRC-043, BRC-063, BRC-066, BRC-072 |
| BR-19 | Budgets, cancellation, and observability | 8 of 17 verified | BRC-006, BRC-014, BRC-015, BRC-020, BRC-024, BRC-027, BRC-029, BRC-032 | BRC-030, BRC-031 | BRC-035, BRC-040, BRC-045, BRC-056, BRC-063, BRC-064, BRC-066 |
| BR-20 | Project-specific integrations | 3 of 11 verified | BRC-002, BRC-010, BRC-034 | — | BRC-050, BRC-051, BRC-052, BRC-053, BRC-055, BRC-057, BRC-060, BRC-066 |
| BR-21 | Release and deployment | 3 of 10 verified | BRC-002, BRC-009, BRC-010 | — | BRC-053, BRC-054, BRC-055, BRC-056, BRC-057, BRC-064, BRC-066 |
| BR-22 | Reproducible delivery and evaluation | 9 of 23 verified | BRC-001, BRC-003, BRC-004, BRC-013, BRC-017, BRC-026, BRC-028, BRC-067, BRC-073 | — | BRC-035, BRC-037, BRC-038, BRC-043, BRC-049, BRC-051, BRC-054, BRC-057, BRC-061, BRC-062, BRC-063, BRC-065, BRC-066, BRC-071 |
| BR-23 | Reusable, versioned engineering skills | 3 of 13 verified | BRC-068, BRC-069, BRC-070 | — | BRC-036, BRC-039, BRC-043, BRC-044, BRC-055, BRC-062, BRC-065, BRC-066, BRC-071, BRC-072 |
| BR-24 | Engineering kit for coding agents (rules, skills, commands, agents and hooks for C++ and Rust) | 1 of 4 verified | BRC-074 | — | BRC-075, BRC-076, BRC-077 |

## Milestone to exit criteria, status and evidence

A milestone status is `verified` (closed: every task is verified and the exit criteria were
demonstrated), `in_progress` (at least one task has started) or absent, shown here as "not
started". "Tasks" counts verified / implemented / planned. For a milestone that is not closed the
evidence column lists the records written so far.

| Milestone | Title | Status | Closed on | Tasks | Exit criteria | Evidence |
|---|---|---|---|---|---|---|
| M0 | Foundation contracts and feasibility | `verified` | 2026-10-31 | 8 / 0 / 0 | Close core language, threat model, storage durability and initial isolation/platform decisions; demonstrate native build and typed CLI protocol. | [records/BRC-067.md](records/BRC-067.md) |
| M1 | Controlled local actions | `verified` | 2026-11-06 | 11 / 0 / 0 | Validate a Blueprint, inspect a target, create an isolated snapshot, apply a revision-checked patch and run a bounded process with durable evidence. | [records/M1-CLOSEOUT.md](records/M1-CLOSEOUT.md) |
| M2 | Complete offline engineering loop | `verified` | 2026-11-07 | 14 / 0 / 0 | A scripted model completes and repairs one C++ and one Rust feature with real build/test results, independent review, cancellation and restart recovery. | [records/M2-CLOSEOUT.md](records/M2-CLOSEOUT.md) |
| M3 | Claude and GPT live backends | `in_progress` | — | 4 / 2 / 1 | Both native provider adapters complete the same bounded feature scenarios; credentials, usage, context and failure handling pass conformance checks. | [records/BRC-029.md](records/BRC-029.md), [records/BRC-032-033.md](records/BRC-032-033.md) |
| M4 | Engineering skills, roles and broader workflows | not started | — | 0 / 0 / 9 | Versioned skills and scoped roles drive architecture/design/PoC/defect/refactor workflows; evaluations expose defects and false positives; collaboration cannot bypass review or share mutable workspaces. | — |
| M5 | Measured performance engineering | not started | — | 0 / 0 / 6 | A declared workload runs baseline and candidate benchmarks and profiles; correctness is retained, metadata is complete and noisy results can be inconclusive. | — |
| M6 | Client integrations and deployment | not started | — | 0 / 0 / 8 | Existing project services/CI/infra are respected; release and deployment artifacts are identity-bound, and apply/health/recovery are exercised in an authorized disposable environment. | — |
| M7 | Host integrations and beta hardening | not started | — | 0 / 0 / 10 | Optional host/MCP/AIDEN import interfaces, native packaging and adversarial recovery tests pass; support matrix and unresolved limitations are explicit. | — |
| K1 | One kit for C++ and Rust | `in_progress` | — | 1 / 0 / 3 | One kit tree serves C++ and Rust repositories by copy or as a plugin; the CLI installs, upgrades and checks it; the engine can validate and select the kit's skills. | [records/BRC-074.md](records/BRC-074.md) |

## Task index

One row per task, in identifier order: where it sits, what it serves and where its evidence is.
A task without evidence is `planned`.

| Task | Title | Milestone | Wave | Status | Requirements | Evidence |
|---|---|---|---|---|---|---|
| BRC-001 | Set scope and provisional native implementation baseline | M0 | M0-W01 | `verified` | BR-01, BR-02, BR-03, BR-22 | [records/BRC-001.md](records/BRC-001.md) |
| BRC-002 | Define authority, trust boundaries and action threat model | M0 | M0-W02 | `verified` | BR-09, BR-10, BR-17, BR-20, BR-21 | [records/BRC-002-003.md](records/BRC-002-003.md) |
| BRC-003 | Create native CLI and reusable core skeleton | M0 | M0-W02 | `verified` | BR-01, BR-22 | [records/BRC-002-003.md](records/BRC-002-003.md) |
| BRC-004 | Define domain types, IDs and versioned machine protocol | M0 | M0-W03 | `verified` | BR-04, BR-07, BR-11, BR-18, BR-22 | [records/BRC-004-006.md](records/BRC-004-006.md) |
| BRC-005 | Prove embedded state and artifact durability model | M0 | M0-W04 | `verified` | BR-11, BR-18 | [records/BRC-005-073.md](records/BRC-005-073.md) |
| BRC-006 | Prove process supervision and host isolation feasibility | M0 | M0-W03 | `verified` | BR-10, BR-19 | [records/BRC-004-006.md](records/BRC-004-006.md) |
| BRC-007 | Implement native Blueprint parsing and structural validation | M1 | M1-W01 | `verified` | BR-06 | [records/BRC-007-010.md](records/BRC-007-010.md) |
| BRC-008 | Implement semantic plan and Blueprint validation | M1 | M1-W02 | `verified` | BR-04, BR-06, BR-07, BR-09 | [records/BRC-008-011.md](records/BRC-008-011.md) |
| BRC-009 | Implement centralized policy evaluation and approval binding | M1 | M1-W03 | `verified` | BR-09, BR-14, BR-21 | [records/BRC-009-012-013.md](records/BRC-009-012-013.md) |
| BRC-010 | Inspect explicit target repositories and existing engineering setup | M1 | M1-W01 | `verified` | BR-02, BR-03, BR-18, BR-20, BR-21 | [records/BRC-007-010.md](records/BRC-007-010.md) |
| BRC-011 | Capture immutable target and configuration snapshots | M1 | M1-W02 | `verified` | BR-03, BR-10, BR-12, BR-18 | [records/BRC-008-011.md](records/BRC-008-011.md) |
| BRC-012 | Create and clean isolated per-run workspaces | M1 | M1-W03 | `verified` | BR-10, BR-12 | [records/BRC-009-012-013.md](records/BRC-009-012-013.md) |
| BRC-013 | Implement immutable evidence storage and provenance | M1 | M1-W03 | `verified` | BR-18, BR-22 | [records/BRC-009-012-013.md](records/BRC-009-012-013.md) |
| BRC-014 | Implement action journal and restart reconciliation | M1 | M1-W04 | `verified` | BR-07, BR-11, BR-19 | [records/BRC-014-068.md](records/BRC-014-068.md) |
| BRC-015 | Implement supervised command action executor | M1 | M1-W05 | `verified` | BR-09, BR-10, BR-13, BR-19 | [records/BRC-015-016.md](records/BRC-015-016.md) |
| BRC-016 | Implement revision-checked patch proposals and application | M1 | M1-W05 | `verified` | BR-09, BR-12 | [records/BRC-015-016.md](records/BRC-015-016.md) |
| BRC-017 | Implement deterministic scripted reasoning backend | M2 | M2-W01 | `verified` | BR-08, BR-16, BR-22 | [records/BRC-017.md](records/BRC-017.md) |
| BRC-018 | Generate structured feature specifications and acceptance criteria | M2 | M2-W03 | `verified` | BR-03, BR-04, BR-05 | [records/BRC-018.md](records/BRC-018.md) |
| BRC-019 | Generate and revise dependency task graphs | M2 | M2-W04 | `verified` | BR-04, BR-06, BR-07 | [records/BRC-019-070.md](records/BRC-019-070.md) |
| BRC-020 | Implement single-worker workflow supervisor | M2 | M2-W05 | `verified` | BR-07, BR-08, BR-11, BR-19 | [records/BRC-020.md](records/BRC-020.md) |
| BRC-021 | Implement Rust project build and test adapter | M2 | M2-W01 | `verified` | BR-02, BR-03, BR-13 | [records/BRC-021-022.md](records/BRC-021-022.md) |
| BRC-022 | Implement C++ project build and test adapter | M2 | M2-W01 | `verified` | BR-02, BR-03, BR-13 | [records/BRC-021-022.md](records/BRC-021-022.md) |
| BRC-023 | Implement verification profiles and check evidence evaluator | M2 | M2-W02 | `verified` | BR-04, BR-13, BR-14 | [records/BRC-023-069.md](records/BRC-023-069.md) |
| BRC-024 | Implement bounded diagnosis and repair cycles | M2 | M2-W06 | `verified` | BR-07, BR-13, BR-19 | [records/BRC-024-025-027.md](records/BRC-024-025-027.md) |
| BRC-025 | Implement independent review and finding disposition | M2 | M2-W06 | `verified` | BR-08, BR-14, BR-18 | [records/BRC-024-025-027.md](records/BRC-024-025-027.md) |
| BRC-026 | Implement deterministic verified-completion and export | M2 | M2-W07 | `verified` | BR-04, BR-14, BR-22 | [records/BRC-026-028.md](records/BRC-026-028.md) |
| BRC-027 | Implement cancellation, deadlines and terminal-state reconciliation | M2 | M2-W06 | `verified` | BR-11, BR-19 | [records/BRC-024-025-027.md](records/BRC-024-025-027.md) |
| BRC-028 | Prove complete offline C++ and Rust feature loops | M2 | M2-W08 | `verified` | BR-01, BR-02, BR-04, BR-07, BR-09, BR-10, BR-11, BR-12, BR-13, BR-14, BR-22 | [records/BRC-026-028.md](records/BRC-026-028.md) |
| BRC-029 | Implement provider-neutral streaming and tool-call contract | M3 | M3-W01 | `verified` | BR-16, BR-18, BR-19 | [records/BRC-029.md](records/BRC-029.md) |
| BRC-030 | Implement GPT direct API adapter | M3 | M3-W03 | `implemented` | BR-16, BR-19 | [records/BRC-030-031.md](records/BRC-030-031.md) |
| BRC-031 | Implement Claude direct API adapter | M3 | M3-W03 | `implemented` | BR-16, BR-19 | [records/BRC-030-031.md](records/BRC-030-031.md) |
| BRC-032 | Implement model routing and run budgets | M3 | M3-W02 | `verified` | BR-08, BR-16, BR-19 | [records/BRC-032-033.md](records/BRC-032-033.md) |
| BRC-033 | Implement bounded context selection and instruction isolation | M3 | M3-W02 | `verified` | BR-03, BR-18 | [records/BRC-032-033.md](records/BRC-032-033.md) |
| BRC-034 | Implement transport-owned credentials and data-egress policy | M3 | M3-W02 | `verified` | BR-09, BR-10, BR-16, BR-18, BR-20 | [records/BRC-034.md](records/BRC-034.md) |
| BRC-035 | Validate live provider parity and full-loop behavior | M3 | M3-W04 | `planned` | BR-02, BR-14, BR-16, BR-19, BR-22 | — |
| BRC-036 | Define configurable engineering agent roles | M4 | M4-W01 | `planned` | BR-05, BR-08, BR-14, BR-23 | — |
| BRC-037 | Implement architecture and documentation workflows | M4 | M4-W02 | `planned` | BR-04, BR-05, BR-18, BR-22 | — |
| BRC-038 | Implement design artifacts and bounded PoC workflows | M4 | M4-W03 | `planned` | BR-05, BR-13, BR-22 | — |
| BRC-039 | Add C++/Rust correctness and concurrency review packs | M4 | M4-W02 | `planned` | BR-02, BR-13, BR-14, BR-23 | — |
| BRC-040 | Add bounded parallel read-only analysis | M4 | M4-W02 | `planned` | BR-07, BR-08, BR-19 | — |
| BRC-041 | Add isolated parallel implementation and serialized integration | M4 | M4-W03 | `planned` | BR-07, BR-08, BR-12, BR-14 | — |
| BRC-042 | Add defect, refactor and maintenance workflow templates | M4 | M4-W03 | `planned` | BR-04, BR-05, BR-07, BR-13, BR-14 | — |
| BRC-043 | Implement project knowledge and resumable context artifacts | M4 | M4-W03 | `planned` | BR-11, BR-18, BR-22, BR-23 | — |
| BRC-044 | Define benchmark workloads and measurement contracts | M5 | M5-W01 | `planned` | BR-04, BR-15, BR-23 | — |
| BRC-045 | Implement C++ and Rust benchmark execution adapters | M5 | M5-W02 | `planned` | BR-02, BR-15, BR-19 | — |
| BRC-046 | Implement platform-aware profiling adapters | M5 | M5-W02 | `planned` | BR-02, BR-15 | — |
| BRC-047 | Implement evidence-driven optimization workflow | M5 | M5-W03 | `planned` | BR-04, BR-13, BR-15 | — |
| BRC-048 | Add compiler, build-cost and artifact inspection profiles | M5 | M5-W02 | `planned` | BR-02, BR-13, BR-15 | — |
| BRC-049 | Add performance regression gates and reports | M5 | M5-W04 | `planned` | BR-14, BR-15, BR-22 | — |
| BRC-050 | Define versioned external integration adapter contract | M6 | M6-W01 | `planned` | BR-09, BR-11, BR-20 | — |
| BRC-051 | Implement configured source-control and issue integrations | M6 | M6-W02 | `planned` | BR-04, BR-20, BR-22 | — |
| BRC-052 | Implement service and database integration verification workflows | M6 | M6-W02 | `planned` | BR-13, BR-20 | — |
| BRC-053 | Discover and model client CI, environments and infrastructure | M6 | M6-W02 | `planned` | BR-03, BR-20, BR-21 | — |
| BRC-054 | Build immutable release artifacts and supply-chain metadata | M6 | M6-W03 | `planned` | BR-13, BR-21, BR-22 | — |
| BRC-055 | Generate deployment plans for selected existing infrastructure | M6 | M6-W04 | `planned` | BR-05, BR-20, BR-21, BR-23 | — |
| BRC-056 | Execute authorized deployments and reconcile results | M6 | M6-W05 | `planned` | BR-09, BR-11, BR-19, BR-21 | — |
| BRC-057 | Validate client-stack preservation end to end | M6 | M6-W06 | `planned` | BR-03, BR-20, BR-21, BR-22 | — |
| BRC-058 | Implement optional Claude Code and Codex delegated backends | M7 | M7-W01 | `planned` | BR-09, BR-10, BR-14, BR-17 | — |
| BRC-059 | Expose native CLI operations through optional MCP | M7 | M7-W01 | `planned` | BR-01, BR-09, BR-17 | — |
| BRC-060 | Implement bounded AIDEN Blueprint import and migration diagnostics | M7 | M7-W01 | `planned` | BR-04, BR-06, BR-20 | — |
| BRC-061 | Package native binaries and document supported installation | M7 | M7-W01 | `planned` | BR-01, BR-02, BR-17, BR-22 | — |
| BRC-062 | Expand CI and evaluation suites across supported workflows | M7 | M7-W01 | `planned` | BR-02, BR-13, BR-15, BR-22, BR-23 | — |
| BRC-063 | Harden observability, privacy and evidence retention | M7 | M7-W01 | `planned` | BR-18, BR-19, BR-22 | — |
| BRC-064 | Run recovery, isolation and authority adversarial suite | M7 | M7-W02 | `planned` | BR-09, BR-10, BR-11, BR-12, BR-17, BR-19, BR-21 | — |
| BRC-065 | Verify documentation, examples and delivery traceability | M7 | M7-W03 | `planned` | BR-04, BR-05, BR-06, BR-22, BR-23 | — |
| BRC-066 | Qualify native beta against full engineering scenarios | M7 | M7-W04 | `planned` | BR-01, BR-02, BR-04, BR-05, BR-06, BR-07, BR-08, BR-09, BR-10, BR-11, BR-12, BR-13, BR-14, BR-15, BR-16, BR-17, BR-18, BR-19, BR-20, BR-21, BR-22, BR-23 | — |
| BRC-067 | Close foundation decisions from storage and process evidence | M0 | M0-W05 | `verified` | BR-01, BR-10, BR-11, BR-22 | [records/BRC-067.md](records/BRC-067.md) |
| BRC-068 | Define versioned skill packages and validation contracts | M1 | M1-W04 | `verified` | BR-06, BR-09, BR-18, BR-23 | [records/BRC-014-068.md](records/BRC-014-068.md) |
| BRC-069 | Load and select skills with reproducible context | M2 | M2-W02 | `verified` | BR-08, BR-18, BR-23 | [records/BRC-023-069.md](records/BRC-023-069.md) |
| BRC-070 | Author initial native engineering skills | M2 | M2-W04 | `verified` | BR-02, BR-04, BR-13, BR-14, BR-23 | [records/BRC-019-070.md](records/BRC-019-070.md) |
| BRC-071 | Evaluate skills and extend engineering skill coverage | M4 | M4-W04 | `planned` | BR-05, BR-14, BR-22, BR-23 | — |
| BRC-072 | Export skills to supported assistant hosts | M7 | M7-W02 | `planned` | BR-17, BR-18, BR-23 | — |
| BRC-073 | Establish local native checks and initial CI configuration | M0 | M0-W04 | `verified` | BR-01, BR-13, BR-22 | [records/BRC-005-073.md](records/BRC-005-073.md) |
| BRC-074 | Consolidate the C++ kit, the Rust kit and the engine into one repository | K1 | K1-W01 | `verified` | BR-24 | [records/BRC-074.md](records/BRC-074.md) |
| BRC-075 | Install, upgrade and check the kit from the CLI | K1 | K1-W02 | `planned` | BR-24 | — |
| BRC-076 | Give the kit's skills engine manifests | K1 | K1-W02 | `planned` | BR-24 | — |
| BRC-077 | Record provenance for adapted skill content | K1 | K1-W03 | `planned` | BR-24 | — |

## What the evidence shows and what it does not

A `verified` task proves its own acceptance criteria and no more. The notes below were recorded
when the tasks were closed. They say which requirements the evidence addresses, what was shown,
and what a reader must not conclude from it. Tasks without a note here state their limits in
their evidence record.

| Task | Status | Requirements addressed | What the evidence shows | What it does not show | Record |
|---|---|---|---|---|---|
| BRC-015 | `verified` | BR-09, BR-10, BR-13, BR-19 | Supervised command execution, within the local execution backend. | Anything outside the local execution backend. | [records/BRC-015-016.md](records/BRC-015-016.md) |
| BRC-016 | `verified` | BR-09, BR-12 | Revision-checked patch application, within the local execution backend. | Anything outside the local execution backend. | [records/BRC-015-016.md](records/BRC-015-016.md) |
| BRC-017 | `verified` | BR-08, BR-16, BR-22 | Deterministic offline responses, typed proposal ingress, and reproducible refusal, invalid-output and defect fixtures. | Agent orchestration or live providers. | [records/BRC-017.md](records/BRC-017.md) |
| BRC-018 | `verified` | BR-03, BR-04, BR-05 | Discovery from the captured candidate, structured requirements and acceptance, protected project settings, and explicit assumptions and gaps. Specification artifacts keep operator and model provenance and immutable request bindings. | Semantic completeness, adequate tests, approval, or architecture and design execution. The checks are structural. | [records/BRC-018.md](records/BRC-018.md) |
| BRC-019 | `verified` | BR-04, BR-06, BR-07 | Admission of the current specification only, versioned dependency and acceptance coverage, and invalidation of immutable revisions. | Live-model adherence, scheduled execution or independent review. | [records/BRC-019-070.md](records/BRC-019-070.md) |
| BRC-020 | `verified` | BR-07, BR-08, BR-11, BR-19 | Deterministic selection of the ready task, role and authority gates, durable workflow cursors, bounded classified retries, exclusive ownership, and crash and process reconciliation. Real Rust and C++ checks advance task progress; an unsupported review stays blocking. | Live-model operation, automatic repair or whole-feature completion. | [records/BRC-020.md](records/BRC-020.md) |
| BRC-021 | `verified` | BR-02, BR-03, BR-13 | Real builds of the Rust fixture, preserved project settings, distinct failure kinds, explicit toolchain authority and evidence bound to the revision. | Aggregation of required checks (BRC-023) or complete feature acceptance (BRC-028). | [records/BRC-021-022.md](records/BRC-021-022.md) |
| BRC-022 | `verified` | BR-02, BR-03, BR-13 | Real builds of the C++ fixture, preserved project settings, distinct failure kinds, explicit toolchain authority and evidence bound to the revision. | Aggregation of required checks (BRC-023) or complete feature acceptance (BRC-028). | [records/BRC-021-022.md](records/BRC-021-022.md) |
| BRC-023 | `verified` | BR-04, BR-13, BR-14 | Frozen requirement and risk profiles, and evaluation of current checks backed by the journal. | Whole-feature completion, authenticated review or behavioural skill quality. | [records/BRC-023-069.md](records/BRC-023-069.md) |
| BRC-024 | `verified` | BR-07, BR-13, BR-19 | Real failing Rust and C++ tests, diagnosis of the current candidate, bounded patch and rerun cycles, and retained failure evidence. | Live-provider quality or whole-feature completion. | [records/BRC-024-025-027.md](records/BRC-024-025-027.md) |
| BRC-025 | `verified` | BR-08, BR-14, BR-18 | A separate, exact reviewer context, authority attested by the host, findings linked to files, stated uncertainty, and dispositions bound to content. | Live-provider quality or whole-feature completion. | [records/BRC-024-025-027.md](records/BRC-024-025-027.md) |
| BRC-027 | `verified` | BR-11, BR-19 | Cooperative model cancellation and deadlines, drain of descendant processes, persisted races between cancellation and result, and crash recovery. A deterministic regression test shows the lock is released by its owner only, without weakening exclusivity. | Live-provider quality or whole-feature completion. | [records/BRC-024-025-027.md](records/BRC-024-025-027.md) |
| BRC-030 | `implemented` | BR-16, BR-19 | A native HTTPS client, a bounded decoder for the provider's stream, tool results bound to their request, observed usage, and the existing durable budgets. Local TLS checks and checks against authored stream fixtures pass. | A real account. The task is not verified until its explicitly configured live scenario passes. | [records/BRC-030-031.md](records/BRC-030-031.md) |
| BRC-031 | `implemented` | BR-16, BR-19 | A native HTTPS client, a bounded decoder for the provider's stream, tool results bound to their request, observed usage, and the existing durable budgets. Local TLS checks and checks against authored stream fixtures pass. | A real account. The task is not verified until its explicitly configured live scenario passes. | [records/BRC-030-031.md](records/BRC-030-031.md) |
| BRC-034 | `verified` | BR-09, BR-10, BR-16, BR-18, BR-20 | Credentials resolved by the host only and kept private, admission of exact destinations, refusal when offline or when egress is not granted, secrets withheld from output, checks before anything is persisted, and real isolation of a reviewed child process's environment and files. | HTTP and TLS behaviour, or live providers. | [records/BRC-034.md](records/BRC-034.md) |
| BRC-069 | `verified` | BR-08, BR-18, BR-23 | Deterministic selection of archived skill packages, handling of conflicts and disabled packages, and bounded immutable context locks. | Whole-feature completion, authenticated review or behavioural skill quality. | [records/BRC-023-069.md](records/BRC-023-069.md) |
| BRC-070 | `verified` | BR-02, BR-04, BR-13, BR-14, BR-23 | Five original skill packages, frozen selection by role and language, and scripted proposal boundaries, next to real native checks. | Live-model adherence, scheduled execution or independent review. | [records/BRC-019-070.md](records/BRC-019-070.md) |

## What can go wrong

| What you see | What it means | What to do |
|---|---|---|
| A requirement with tasks only under "Planned" | Nothing of it is built | Do not describe it as a feature; name the task ids when you mention it |
| A task is `verified` and a behaviour you expect is missing | The behaviour is outside the task's acceptance criteria | Read the task's criteria in [VALIDATION.md](VALIDATION.md) and the limits in its record |
| An evidence link opens a record that names a file or command that does not exist | Records are never rewritten; the file or command has moved since | Read [records/README.md](records/README.md) for how to read a record |
| `stale: planning/TRACEABILITY.md` from `python3 -I eng/gen-planning-views.py --check` | `tasks.json` changed after this file was written | Run `python3 -I eng/gen-planning-views.py` |

**Read next:** [VALIDATION.md](VALIDATION.md) for the acceptance criteria behind each status,
[../docs/requirements.md](../docs/requirements.md) for the full text of BR-01 to BR-24, and
[records/README.md](records/README.md) for the evidence records.
