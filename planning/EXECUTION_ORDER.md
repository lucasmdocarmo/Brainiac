# Execution order

**Who this is for:** An engineer or a coding agent who is about to pick the next backlog task, or
who wants to see how far the project has come.

This file lists every task of the Brainiac backlog in the order it can be worked on. After reading
it you can name the tasks that can start now, say what every other task waits for, and see which
milestone the project is in.

This file is generated from [tasks.json](tasks.json) (schema `brainiac-backlog/v2`, revision
3, dated 2026-12-14) by `eng/gen-planning-views.py`. Do not edit it by hand: change
`tasks.json` and run `python3 -I eng/gen-planning-views.py`. [README.md](README.md) explains the
backlog, its fields and the generator.

## Terms

| Term | Meaning |
|---|---|
| Backlog | The file [tasks.json](tasks.json). It is the only place where tasks and their statuses are stored. |
| Task | One unit of work with an identifier `BRC-nnn`, for example BRC-015. |
| Status | How far a task is: `planned` (not accepted as started), `implemented` (built, with checks still missing) or `verified` (every acceptance criterion has evidence). |
| Dependency | A task that must be `verified` before another task starts. Tasks list their dependencies in `depends_on`. |
| Milestone | A group of tasks that ends in one demonstrable result: M0 to M7 for the engine, K1 for the kit. A milestone is closed when its status is `verified`. |
| Milestone gate | The rule that a task starts only after the milestones before its own are closed. |
| Wave | A group of tasks of one milestone that do not depend on each other. Waves are numbered inside a milestone, for example M2-W04. |

## Why the order is not the task number

A task number is a name, not a position. BRC-067 closes milestone M0, and BRC-034 is worked before
BRC-030. The order comes from two rules, and the waves below are those two rules written out:

1. **Dependencies.** A task starts only when every task in its `depends_on` list is `verified`.
   Without this rule a task is built on work that nobody has shown to be correct, and its own
   evidence proves nothing.
2. **Milestone gates.** A task of milestone M4 starts only when M0, M1, M2 and M3 are closed.
   Milestone K1 (the kit) runs beside the engine milestones and needs only M1 closed. Without this
   rule work spreads over many half-finished milestones and none of them can be demonstrated.

A wave permits independent work on its tasks. It does not ask for several writers or several
agents at once. When a task is blocked, the tasks that depend on it stop too: their statuses stay
as they are and nobody relabels a result to get past the block.

The backlog states these rules itself, in its `execution_policy` object:

| Policy field | Text in the backlog |
|---|---|
| `order` | Milestone order M0 through M7 for the engine; task dependencies determine order within each milestone. K1 (the kit) depends on no engine milestone after M1 and proceeds beside them. |
| `readiness` | All task dependencies verified and prior milestone exit accepted; planned actions are not execution authority. |
| `progress` | Record implementation and check evidence before changing task/action status; retain failures and unavailable checks. |
| `scope` | Local development. External operations require authority for the specific action. |

## Where the work stands

One row per milestone. "First unfinished wave" is the first wave that still has a task that is not
`verified`; a dash means the milestone has none.

| Milestone | Title | Status | Verified | Implemented | Planned | First unfinished wave |
|---|---|---|---|---|---|---|
| M0 | Foundation contracts and feasibility | `verified` | 8 | 0 | 0 | — |
| M1 | Controlled local actions | `verified` | 11 | 0 | 0 | — |
| M2 | Complete offline engineering loop | `verified` | 14 | 0 | 0 | — |
| M3 | Claude and GPT live backends | `in_progress` | 4 | 2 | 1 | M3-W03 |
| M4 | Engineering skills, roles and broader workflows | not started | 0 | 0 | 9 | M4-W01 |
| M5 | Measured performance engineering | not started | 0 | 0 | 6 | M5-W01 |
| M6 | Client integrations and deployment | not started | 0 | 0 | 8 | M6-W01 |
| M7 | Host integrations and beta hardening | not started | 0 | 0 | 10 | M7-W01 |
| K1 | One kit for C++ and Rust | `in_progress` | 1 | 0 | 3 | K1-W02 |
| All | 77 tasks | `in_progress` | 38 | 2 | 37 |  |

## What can start now

These tasks have every dependency `verified` and every milestone before their own closed. A task
that is `implemented` comes first: it is finished by getting the evidence it still lacks, not by
starting something new.

| Task | Title | Wave | Status | What to do |
|---|---|---|---|---|
| BRC-030 | Implement GPT direct API adapter | M3-W03 | `implemented` | Finish verification. The adapter is built and its local checks pass. Its acceptance also requires one small live scenario against a real account, configured explicitly by the operator. That scenario has not been run. |
| BRC-031 | Implement Claude direct API adapter | M3-W03 | `implemented` | Finish verification. The adapter is built and its local checks pass. Its acceptance also requires one small live scenario against a real account, configured explicitly by the operator. That scenario has not been run. |
| BRC-075 | Install, upgrade and check the kit from the CLI | K1-W02 | `planned` | Start. Every dependency is verified. |
| BRC-076 | Give the kit's skills engine manifests | K1-W02 | `planned` | Start. Every dependency is verified. |

## Ready except for the milestone gate

Every dependency of these tasks is `verified`, and a milestone before their own is not closed.
They start when the milestones in the last column are closed.

| Task | Title | Wave | Milestones that must close first |
|---|---|---|---|
| BRC-036 | Define configurable engineering agent roles | M4-W01 | M3 |
| BRC-050 | Define versioned external integration adapter contract | M6-W01 | M3, M4, M5 |
| BRC-058 | Implement optional Claude Code and Codex delegated backends | M7-W01 | M3, M4, M5, M6 |
| BRC-059 | Expose native CLI operations through optional MCP | M7-W01 | M3, M4, M5, M6 |

## All waves, in order

One row per task. "Depends on" is the task's `depends_on` list. "Waits for" names what stands
between the task and its start today: dependencies that are not `verified`, and milestones that
must close first. A dash means nothing is in the way: the task is `verified`, or it can start.

| Wave | Task | Title | Status | Depends on | Waits for |
|---|---|---|---|---|---|
| M0-W01 | BRC-001 | Set scope and provisional native implementation baseline | `verified` | — | — |
| M0-W02 | BRC-002 | Define authority, trust boundaries and action threat model | `verified` | BRC-001 | — |
| M0-W02 | BRC-003 | Create native CLI and reusable core skeleton | `verified` | BRC-001 | — |
| M0-W03 | BRC-004 | Define domain types, IDs and versioned machine protocol | `verified` | BRC-002, BRC-003 | — |
| M0-W03 | BRC-006 | Prove process supervision and host isolation feasibility | `verified` | BRC-002, BRC-003 | — |
| M0-W04 | BRC-005 | Prove embedded state and artifact durability model | `verified` | BRC-003, BRC-004 | — |
| M0-W04 | BRC-073 | Establish local native checks and initial CI configuration | `verified` | BRC-003, BRC-004 | — |
| M0-W05 | BRC-067 | Close foundation decisions from storage and process evidence | `verified` | BRC-005, BRC-006, BRC-073 | — |
| M1-W01 | BRC-007 | Implement native Blueprint parsing and structural validation | `verified` | BRC-004, BRC-067 | — |
| M1-W01 | BRC-010 | Inspect explicit target repositories and existing engineering setup | `verified` | BRC-004, BRC-067 | — |
| M1-W02 | BRC-008 | Implement semantic plan and Blueprint validation | `verified` | BRC-007 | — |
| M1-W02 | BRC-011 | Capture immutable target and configuration snapshots | `verified` | BRC-005, BRC-010 | — |
| M1-W03 | BRC-009 | Implement centralized policy evaluation and approval binding | `verified` | BRC-002, BRC-004, BRC-008 | — |
| M1-W03 | BRC-012 | Create and clean isolated per-run workspaces | `verified` | BRC-006, BRC-011 | — |
| M1-W03 | BRC-013 | Implement immutable evidence storage and provenance | `verified` | BRC-004, BRC-005, BRC-011 | — |
| M1-W04 | BRC-014 | Implement action journal and restart reconciliation | `verified` | BRC-005, BRC-009, BRC-013 | — |
| M1-W04 | BRC-068 | Define versioned skill packages and validation contracts | `verified` | BRC-004, BRC-009 | — |
| M1-W05 | BRC-015 | Implement supervised command action executor | `verified` | BRC-006, BRC-009, BRC-012, BRC-014 | — |
| M1-W05 | BRC-016 | Implement revision-checked patch proposals and application | `verified` | BRC-009, BRC-011, BRC-012, BRC-014 | — |
| M2-W01 | BRC-017 | Implement deterministic scripted reasoning backend | `verified` | BRC-004, BRC-067 | — |
| M2-W01 | BRC-021 | Implement Rust project build and test adapter | `verified` | BRC-010, BRC-013, BRC-015 | — |
| M2-W01 | BRC-022 | Implement C++ project build and test adapter | `verified` | BRC-010, BRC-013, BRC-015 | — |
| M2-W02 | BRC-023 | Implement verification profiles and check evidence evaluator | `verified` | BRC-008, BRC-013, BRC-021, BRC-022 | — |
| M2-W02 | BRC-069 | Load and select skills with reproducible context | `verified` | BRC-068, BRC-013, BRC-017 | — |
| M2-W03 | BRC-018 | Generate structured feature specifications and acceptance criteria | `verified` | BRC-008, BRC-010, BRC-017, BRC-069 | — |
| M2-W04 | BRC-019 | Generate and revise dependency task graphs | `verified` | BRC-008, BRC-018 | — |
| M2-W04 | BRC-070 | Author initial native engineering skills | `verified` | BRC-069, BRC-018, BRC-021, BRC-022 | — |
| M2-W05 | BRC-020 | Implement single-worker workflow supervisor | `verified` | BRC-009, BRC-014, BRC-016, BRC-017, BRC-019 | — |
| M2-W06 | BRC-024 | Implement bounded diagnosis and repair cycles | `verified` | BRC-016, BRC-020, BRC-023 | — |
| M2-W06 | BRC-025 | Implement independent review and finding disposition | `verified` | BRC-013, BRC-020, BRC-023 | — |
| M2-W06 | BRC-027 | Implement cancellation, deadlines and terminal-state reconciliation | `verified` | BRC-014, BRC-015, BRC-020 | — |
| M2-W07 | BRC-026 | Implement deterministic verified-completion and export | `verified` | BRC-019, BRC-023, BRC-025 | — |
| M2-W08 | BRC-028 | Prove complete offline C++ and Rust feature loops | `verified` | BRC-024, BRC-026, BRC-027, BRC-070 | — |
| M3-W01 | BRC-029 | Implement provider-neutral streaming and tool-call contract | `verified` | BRC-017, BRC-020, BRC-027 | — |
| M3-W02 | BRC-032 | Implement model routing and run budgets | `verified` | BRC-029 | — |
| M3-W02 | BRC-033 | Implement bounded context selection and instruction isolation | `verified` | BRC-010, BRC-013, BRC-018, BRC-029, BRC-069 | — |
| M3-W02 | BRC-034 | Implement transport-owned credentials and data-egress policy | `verified` | BRC-002, BRC-006, BRC-029 | — |
| M3-W03 | BRC-030 | Implement GPT direct API adapter | `implemented` | BRC-029, BRC-034 | its own verification |
| M3-W03 | BRC-031 | Implement Claude direct API adapter | `implemented` | BRC-029, BRC-034 | its own verification |
| M3-W04 | BRC-035 | Validate live provider parity and full-loop behavior | `planned` | BRC-028, BRC-030, BRC-031, BRC-032, BRC-033 | BRC-030, BRC-031 |
| M4-W01 | BRC-036 | Define configurable engineering agent roles | `planned` | BRC-025, BRC-032, BRC-033, BRC-070 | milestone M3 |
| M4-W02 | BRC-037 | Implement architecture and documentation workflows | `planned` | BRC-018, BRC-026, BRC-036 | BRC-036; milestone M3 |
| M4-W02 | BRC-039 | Add C++/Rust correctness and concurrency review packs | `planned` | BRC-021, BRC-022, BRC-025, BRC-036, BRC-070 | BRC-036; milestone M3 |
| M4-W02 | BRC-040 | Add bounded parallel read-only analysis | `planned` | BRC-020, BRC-027, BRC-036 | BRC-036; milestone M3 |
| M4-W03 | BRC-038 | Implement design artifacts and bounded PoC workflows | `planned` | BRC-015, BRC-026, BRC-037 | BRC-037; milestone M3 |
| M4-W03 | BRC-041 | Add isolated parallel implementation and serialized integration | `planned` | BRC-012, BRC-016, BRC-025, BRC-040 | BRC-040; milestone M3 |
| M4-W03 | BRC-042 | Add defect, refactor and maintenance workflow templates | `planned` | BRC-019, BRC-023, BRC-037, BRC-039 | BRC-037, BRC-039; milestone M3 |
| M4-W03 | BRC-043 | Implement project knowledge and resumable context artifacts | `planned` | BRC-013, BRC-033, BRC-037 | BRC-037; milestone M3 |
| M4-W04 | BRC-071 | Evaluate skills and extend engineering skill coverage | `planned` | BRC-070, BRC-036, BRC-039, BRC-043 | BRC-036, BRC-039, BRC-043; milestone M3 |
| M5-W01 | BRC-044 | Define benchmark workloads and measurement contracts | `planned` | BRC-023, BRC-037, BRC-071 | BRC-037, BRC-071; milestones M3, M4 |
| M5-W02 | BRC-045 | Implement C++ and Rust benchmark execution adapters | `planned` | BRC-015, BRC-021, BRC-022, BRC-044 | BRC-044; milestones M3, M4 |
| M5-W02 | BRC-046 | Implement platform-aware profiling adapters | `planned` | BRC-006, BRC-015, BRC-044 | BRC-044; milestones M3, M4 |
| M5-W02 | BRC-048 | Add compiler, build-cost and artifact inspection profiles | `planned` | BRC-021, BRC-022, BRC-044 | BRC-044; milestones M3, M4 |
| M5-W03 | BRC-047 | Implement evidence-driven optimization workflow | `planned` | BRC-024, BRC-039, BRC-045, BRC-046 | BRC-039, BRC-045, BRC-046; milestones M3, M4 |
| M5-W04 | BRC-049 | Add performance regression gates and reports | `planned` | BRC-026, BRC-045, BRC-047, BRC-048 | BRC-045, BRC-047, BRC-048; milestones M3, M4 |
| M6-W01 | BRC-050 | Define versioned external integration adapter contract | `planned` | BRC-004, BRC-009, BRC-014, BRC-034 | milestones M3, M4, M5 |
| M6-W02 | BRC-051 | Implement configured source-control and issue integrations | `planned` | BRC-026, BRC-050 | BRC-050; milestones M3, M4, M5 |
| M6-W02 | BRC-052 | Implement service and database integration verification workflows | `planned` | BRC-023, BRC-050 | BRC-050; milestones M3, M4, M5 |
| M6-W02 | BRC-053 | Discover and model client CI, environments and infrastructure | `planned` | BRC-010, BRC-050 | BRC-050; milestones M3, M4, M5 |
| M6-W03 | BRC-054 | Build immutable release artifacts and supply-chain metadata | `planned` | BRC-023, BRC-026, BRC-053 | BRC-053; milestones M3, M4, M5 |
| M6-W04 | BRC-055 | Generate deployment plans for selected existing infrastructure | `planned` | BRC-009, BRC-050, BRC-053, BRC-054, BRC-071 | BRC-050, BRC-053, BRC-054, BRC-071; milestones M3, M4, M5 |
| M6-W05 | BRC-056 | Execute authorized deployments and reconcile results | `planned` | BRC-014, BRC-027, BRC-052, BRC-055 | BRC-052, BRC-055; milestones M3, M4, M5 |
| M6-W06 | BRC-057 | Validate client-stack preservation end to end | `planned` | BRC-051, BRC-052, BRC-056 | BRC-051, BRC-052, BRC-056; milestones M3, M4, M5 |
| M7-W01 | BRC-058 | Implement optional Claude Code and Codex delegated backends | `planned` | BRC-009, BRC-015, BRC-025, BRC-029, BRC-034 | milestones M3, M4, M5, M6 |
| M7-W01 | BRC-059 | Expose native CLI operations through optional MCP | `planned` | BRC-004, BRC-009, BRC-020, BRC-026 | milestones M3, M4, M5, M6 |
| M7-W01 | BRC-060 | Implement bounded AIDEN Blueprint import and migration diagnostics | `planned` | BRC-007, BRC-008, BRC-019, BRC-050 | BRC-050; milestones M3, M4, M5, M6 |
| M7-W01 | BRC-061 | Package native binaries and document supported installation | `planned` | BRC-003, BRC-028, BRC-035 | BRC-035; milestones M3, M4, M5, M6 |
| M7-W01 | BRC-062 | Expand CI and evaluation suites across supported workflows | `planned` | BRC-028, BRC-035, BRC-039, BRC-049, BRC-073, BRC-071 | BRC-035, BRC-039, BRC-049, BRC-071; milestones M3, M4, M5, M6 |
| M7-W01 | BRC-063 | Harden observability, privacy and evidence retention | `planned` | BRC-013, BRC-027, BRC-032, BRC-043 | BRC-043; milestones M3, M4, M5, M6 |
| M7-W02 | BRC-064 | Run recovery, isolation and authority adversarial suite | `planned` | BRC-014, BRC-027, BRC-034, BRC-041, BRC-056, BRC-058, BRC-059 | BRC-041, BRC-056, BRC-058, BRC-059; milestones M3, M4, M5, M6 |
| M7-W02 | BRC-072 | Export skills to supported assistant hosts | `planned` | BRC-071, BRC-058 | BRC-071, BRC-058; milestones M3, M4, M5, M6 |
| M7-W03 | BRC-065 | Verify documentation, examples and delivery traceability | `planned` | BRC-026, BRC-037, BRC-049, BRC-057, BRC-060, BRC-061, BRC-072 | BRC-037, BRC-049, BRC-057, BRC-060, BRC-061, BRC-072; milestones M3, M4, M5, M6 |
| M7-W04 | BRC-066 | Qualify native beta against full engineering scenarios | `planned` | BRC-035, BRC-042, BRC-057, BRC-058, BRC-059, BRC-061, BRC-062, BRC-063, BRC-064, BRC-065, BRC-071, BRC-072 | BRC-035, BRC-042, BRC-057, BRC-058, BRC-059, BRC-061, BRC-062, BRC-063, BRC-064, BRC-065, BRC-071, BRC-072; milestones M3, M4, M5, M6 |
| K1-W01 | BRC-074 | Consolidate the C++ kit, the Rust kit and the engine into one repository | `verified` | — | — |
| K1-W02 | BRC-075 | Install, upgrade and check the kit from the CLI | `planned` | BRC-074 | — |
| K1-W02 | BRC-076 | Give the kit's skills engine manifests | `planned` | BRC-074, BRC-068 | — |
| K1-W03 | BRC-077 | Record provenance for adapted skill content | `planned` | BRC-076 | BRC-076 |

## What can go wrong

| What you see | What it means | What to do |
|---|---|---|
| A task you want to start has an entry in "Waits for" | A dependency is not `verified`, or an earlier milestone is not closed | Work on the tasks under "What can start now" instead |
| `stale: planning/EXECUTION_ORDER.md` from `python3 -I eng/gen-planning-views.py --check` | `tasks.json` changed after this file was written | Run `python3 -I eng/gen-planning-views.py` |
| The generator exits 2 with `backlog check failed` | `tasks.json` breaks a rule, for example a task placed in a wave before one of its dependencies | Fix `tasks.json`; the message names the task. [README.md](README.md) lists the rules |

**Read next:** [README.md](README.md) for the backlog's fields and how to close a task,
[VALIDATION.md](VALIDATION.md) for the acceptance criteria of the task you picked, and
[../docs/roadmap.md](../docs/roadmap.md) for what each milestone delivers.
