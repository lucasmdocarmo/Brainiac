#!/usr/bin/env python3
"""Writes the three Markdown views of the backlog from planning/tasks.json.

    python3 -I eng/gen-planning-views.py           write the three files
    python3 -I eng/gen-planning-views.py --check   exit 1 when a file on disk differs from what
                                                   would be written (nothing is written)

The views are planning/EXECUTION_ORDER.md, planning/TRACEABILITY.md and planning/VALIDATION.md.
Every byte of them comes from two places: planning/tasks.json (the backlog, the single source of
truth) and the constants in this file (the hand-written introductions, and a few facts recorded
when tasks were closed that the backlog has no field for). The output has no timestamp and does
not depend on the machine, so the same backlog always gives the same three files.

Before anything is written the backlog is checked (identifiers unique, references resolve, the
dependency graph has no cycle, every task is in exactly one wave after its dependencies, statuses
agree with actions and evidence). A backlog that fails a check is not rendered.

Exit status: 0 written, or --check found no difference; 1 --check found a stale or missing file;
2 wrong arguments, or the backlog cannot be read or fails a check.

Python 3 standard library only. Run it with -I so that no environment variable or user
site-packages directory can change what it imports.
"""

import json
import os
import re
import sys
import textwrap

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BACKLOG = "planning/tasks.json"
SCHEMA = "brainiac-backlog/v2"
GENERATOR = "eng/gen-planning-views.py"
TASK_STATUSES = ("verified", "implemented", "planned")
MILESTONE_STATUSES = ("verified", "in_progress")
RECORDS_PREFIX = "planning/records/"

# Milestones named M<number> are worked in number order: a task of M<n> may start only when every
# earlier M milestone is verified. A milestone with another name runs beside them and opens when
# the milestone named here is verified. This restates `execution_policy.order` of the backlog:
# "K1 (the kit) depends on no engine milestone after M1 and proceeds beside them."
SIDE_MILESTONE_GATE = {"K1": "M1"}

# --- Facts recorded at task close that the backlog has no field for ------------------------------
# Keyed by task id (or milestone id). The generator refuses to run when a key names a task or a
# requirement that the backlog does not have, so these cannot drift silently.

# What a task that is `implemented` still needs before it can be `verified`.
# An entry for a task that is already `verified` is an error: delete it when the task closes.
OPEN_ITEMS = {
    "BRC-030": (
        "The adapter is built and its local checks pass. Its acceptance also requires one small "
        "live scenario against a real account, configured explicitly by the operator. That "
        "scenario has not been run."
    ),
    "BRC-031": (
        "The adapter is built and its local checks pass. Its acceptance also requires one small "
        "live scenario against a real account, configured explicitly by the operator. That "
        "scenario has not been run."
    ),
}

# What the evidence of a task shows, and what it does not show.
# requirements: the requirement ids the evidence addresses (a subset of the task's own).
SCOPE_NOTES = {
    "BRC-015": {
        "requirements": ["BR-09", "BR-10", "BR-13", "BR-19"],
        "shows": "Supervised command execution, within the local execution backend.",
        "does_not_show": "Anything outside the local execution backend.",
    },
    "BRC-016": {
        "requirements": ["BR-09", "BR-12"],
        "shows": "Revision-checked patch application, within the local execution backend.",
        "does_not_show": "Anything outside the local execution backend.",
    },
    "BRC-017": {
        "requirements": ["BR-08", "BR-16", "BR-22"],
        "shows": (
            "Deterministic offline responses, typed proposal ingress, and reproducible refusal, "
            "invalid-output and defect fixtures."
        ),
        "does_not_show": "Agent orchestration or live providers.",
    },
    "BRC-018": {
        "requirements": ["BR-03", "BR-04", "BR-05"],
        "shows": (
            "Discovery from the captured candidate, structured requirements and acceptance, "
            "protected project settings, and explicit assumptions and gaps. Specification "
            "artifacts keep operator and model provenance and immutable request bindings."
        ),
        "does_not_show": (
            "Semantic completeness, adequate tests, approval, or architecture and design "
            "execution. The checks are structural."
        ),
    },
    "BRC-019": {
        "requirements": ["BR-04", "BR-06", "BR-07"],
        "shows": (
            "Admission of the current specification only, versioned dependency and acceptance "
            "coverage, and invalidation of immutable revisions."
        ),
        "does_not_show": "Live-model adherence, scheduled execution or independent review.",
    },
    "BRC-020": {
        "requirements": ["BR-07", "BR-08", "BR-11", "BR-19"],
        "shows": (
            "Deterministic selection of the ready task, role and authority gates, durable "
            "workflow cursors, bounded classified retries, exclusive ownership, and crash and "
            "process reconciliation. Real Rust and C++ checks advance task progress; an "
            "unsupported review stays blocking."
        ),
        "does_not_show": "Live-model operation, automatic repair or whole-feature completion.",
    },
    "BRC-021": {
        "requirements": ["BR-02", "BR-03", "BR-13"],
        "shows": (
            "Real builds of the Rust fixture, preserved project settings, distinct failure "
            "kinds, explicit toolchain authority and evidence bound to the revision."
        ),
        "does_not_show": (
            "Aggregation of required checks (BRC-023) or complete feature acceptance (BRC-028)."
        ),
    },
    "BRC-022": {
        "requirements": ["BR-02", "BR-03", "BR-13"],
        "shows": (
            "Real builds of the C++ fixture, preserved project settings, distinct failure "
            "kinds, explicit toolchain authority and evidence bound to the revision."
        ),
        "does_not_show": (
            "Aggregation of required checks (BRC-023) or complete feature acceptance (BRC-028)."
        ),
    },
    "BRC-023": {
        "requirements": ["BR-04", "BR-13", "BR-14"],
        "shows": (
            "Frozen requirement and risk profiles, and evaluation of current checks backed by "
            "the journal."
        ),
        "does_not_show": (
            "Whole-feature completion, authenticated review or behavioural skill quality."
        ),
    },
    "BRC-024": {
        "requirements": ["BR-07", "BR-13", "BR-19"],
        "shows": (
            "Real failing Rust and C++ tests, diagnosis of the current candidate, bounded patch "
            "and rerun cycles, and retained failure evidence."
        ),
        "does_not_show": "Live-provider quality or whole-feature completion.",
    },
    "BRC-025": {
        "requirements": ["BR-08", "BR-14", "BR-18"],
        "shows": (
            "A separate, exact reviewer context, authority attested by the host, findings linked "
            "to files, stated uncertainty, and dispositions bound to content."
        ),
        "does_not_show": "Live-provider quality or whole-feature completion.",
    },
    "BRC-027": {
        "requirements": ["BR-11", "BR-19"],
        "shows": (
            "Cooperative model cancellation and deadlines, drain of descendant processes, "
            "persisted races between cancellation and result, and crash recovery. A "
            "deterministic regression test shows the lock is released by its owner only, "
            "without weakening exclusivity."
        ),
        "does_not_show": "Live-provider quality or whole-feature completion.",
    },
    "BRC-030": {
        "requirements": ["BR-16", "BR-19"],
        "shows": (
            "A native HTTPS client, a bounded decoder for the provider's stream, tool results "
            "bound to their request, observed usage, and the existing durable budgets. Local "
            "TLS checks and checks against authored stream fixtures pass."
        ),
        "does_not_show": (
            "A real account. The task is not verified until its explicitly configured live "
            "scenario passes."
        ),
    },
    "BRC-031": {
        "requirements": ["BR-16", "BR-19"],
        "shows": (
            "A native HTTPS client, a bounded decoder for the provider's stream, tool results "
            "bound to their request, observed usage, and the existing durable budgets. Local "
            "TLS checks and checks against authored stream fixtures pass."
        ),
        "does_not_show": (
            "A real account. The task is not verified until its explicitly configured live "
            "scenario passes."
        ),
    },
    "BRC-034": {
        "requirements": ["BR-09", "BR-10", "BR-16", "BR-18", "BR-20"],
        "shows": (
            "Credentials resolved by the host only and kept private, admission of exact "
            "destinations, refusal when offline or when egress is not granted, secrets withheld "
            "from output, checks before anything is persisted, and real isolation of a reviewed "
            "child process's environment and files."
        ),
        "does_not_show": "HTTP and TLS behaviour, or live providers.",
    },
    "BRC-069": {
        "requirements": ["BR-08", "BR-18", "BR-23"],
        "shows": (
            "Deterministic selection of archived skill packages, handling of conflicts and "
            "disabled packages, and bounded immutable context locks."
        ),
        "does_not_show": (
            "Whole-feature completion, authenticated review or behavioural skill quality."
        ),
    },
    "BRC-070": {
        "requirements": ["BR-02", "BR-04", "BR-13", "BR-14", "BR-23"],
        "shows": (
            "Five original skill packages, frozen selection by role and language, and scripted "
            "proposal boundaries, next to real native checks."
        ),
        "does_not_show": "Live-model adherence, scheduled execution or independent review.",
    },
}

# Check runs recorded when tasks were closed: the command, what it printed in summary, and the
# limits stated at the time. `covers` lists task and milestone ids; an empty list means the run
# was about the backlog as a whole. `records` are paths relative to planning/.
RECORDED_RUNS = [
    {
        "id": "V-01",
        "date": "2026-10-29",
        "covers": [],
        "scope": "The backlog itself at revision 2, before any task was started.",
        "check": (
            "Authoring-time scripts kept outside the repository. They parsed the JSON and "
            "checked references, graph order, action and status integrity, agreement between "
            "the rendered views and the backlog, links, line anchors, code fences and trailing "
            "whitespace."
        ),
        "result": (
            "73 unique task ids and 148 unique action ids in eight milestones; every task and "
            "action was `planned`. All 23 requirements had a task and every requirement and dependency "
            "reference resolved. The dependency graph had no cycle. Every task had deliverables "
            "and at least two acceptance criteria. The 40 waves held every task exactly once, "
            "with dependencies in earlier waves. Both project Blueprint examples and the shared "
            "workflow example parsed as JSON. All 94 local Markdown links resolved across 29 "
            "files."
        ),
        "backlog": "73 tasks, all planned.",
        "limits": (
            "Structural only. No Brainiac executable existed, so no example was checked against "
            "a runtime schema, and no build, model call, benchmark or infrastructure operation "
            "was performed."
        ),
        "records": [],
    },
    {
        "id": "V-02",
        "date": "2026-11-06",
        "covers": ["BRC-021", "BRC-022"],
        "scope": "Close of wave M2-W01.",
        "check": "`make check`",
        "result": (
            "Passed with 5 unit tests, 59 integration tests, 1 compile-fail doctest and the "
            "storage probe. Action, status and dependency consistency of the backlog and the "
            "local links were checked after the update."
        ),
        "backlog": "22 tasks verified, 51 planned.",
        "limits": "Not an independent implementation review. No other host is qualified.",
        "records": ["records/BRC-021-022.md"],
    },
    {
        "id": "V-03",
        "date": "2026-11-06",
        "covers": ["BRC-023", "BRC-069"],
        "scope": "Close of wave M2-W02.",
        "check": "`make check`, and validation of the governed Blueprint example",
        "result": (
            "Passed with 5 unit tests, 70 integration tests, 1 compile-fail doctest and the "
            "storage probe. The governed Blueprint example validated."
        ),
        "backlog": "24 tasks verified, 49 planned.",
        "limits": "See the record.",
        "records": ["records/BRC-023-069.md"],
    },
    {
        "id": "V-04",
        "date": "2026-11-06",
        "covers": ["BRC-018"],
        "scope": "Close of wave M2-W03.",
        "check": "`make check`, and validation of the specification Blueprint and script templates",
        "result": (
            "Exit 0: formatting, Clippy with warnings denied, locked offline all-target build, "
            "5 unit tests, 79 integration tests, 1 compile-fail doctest and the storage recovery "
            "and corruption probe. Nine new specification tests passed. Four ignored child "
            "entry points were exercised by their parent tests. The specification Blueprint and "
            "both script templates validated. Candidate fingerprint over 124 files."
        ),
        "backlog": "25 tasks verified, 48 planned.",
        "limits": "See the record.",
        "records": ["records/BRC-018.md"],
    },
    {
        "id": "V-05",
        "date": "2026-11-07",
        "covers": ["BRC-019", "BRC-070"],
        "scope": "Close of wave M2-W04.",
        "check": "`make check`, and validation of the planning Blueprints, skill packages and script",
        "result": (
            "Exit 0 on the complete rerun: formatting, Clippy with warnings denied, locked "
            "offline all-target build, 5 unit tests, 89 integration tests, 1 compile-fail "
            "doctest and the storage recovery and corruption probe. Ten new planning tests "
            "passed. Four ignored child entry points were driven by their parent tests. Both "
            "planning Blueprints, all five skill packages and the parser task-plan script "
            "validated. Candidate fingerprint over 146 files."
        ),
        "backlog": "27 tasks verified, 46 planned.",
        "limits": (
            "An earlier run failed with `workspace_busy` and an optional PyYAML helper was "
            "unavailable; both are kept in the record."
        ),
        "records": ["records/BRC-019-070.md"],
    },
    {
        "id": "V-06",
        "date": "2026-11-07",
        "covers": ["BRC-020"],
        "scope": "Close of wave M2-W05.",
        "check": "`make check`, a schema migration probe, and parsing of the design example",
        "result": (
            "Exit 0: formatting, Clippy with warnings denied, locked offline all-target build, "
            "7 unit tests, 97 integration tests, 1 compile-fail doctest and the storage recovery "
            "and corruption probe. Five ignored child entry points were driven by their parent "
            "tests. Eight supervisor integration tests and two parent-driven crash tests cover "
            "real Rust and C++ execution, policy, budget and gate enforcement, retries, "
            "ownership and recovery. A separate synthetic schema-1 migration probe kept attempt "
            "and event rows exactly. The design example passed protocol parsing and digest "
            "checks. Candidate fingerprint over 154 files."
        ),
        "backlog": "28 tasks verified, 45 planned.",
        "limits": "See the record.",
        "records": ["records/BRC-020.md"],
    },
    {
        "id": "V-07",
        "date": "2026-11-07",
        "covers": ["BRC-024", "BRC-025", "BRC-027"],
        "scope": "Close of wave M2-W06.",
        "check": "`make check`, and replay of the examples",
        "result": (
            "Exit 0: formatting, Clippy with warnings denied, locked offline all-target build, "
            "8 unit tests, 104 integration tests, 1 compile-fail doctest and the storage "
            "recovery and corruption checks. Six ignored child entry points were driven by "
            "their parent tests. The examples parsed and replayed, and the disposition binding "
            "matched its canonical SHA-256. The inherited-lock regression test failed before "
            "the explicit owner-scoped unlock and passed after it. Candidate fingerprint over "
            "170 files."
        ),
        "backlog": "31 tasks verified, 42 planned.",
        "limits": (
            "Earlier failures (gate assertions, fixture permissions, `workspace_busy` runs) are "
            "kept in the record."
        ),
        "records": ["records/BRC-024-025-027.md"],
    },
    {
        "id": "V-08",
        "date": "2026-11-07",
        "covers": ["M2", "BRC-026", "BRC-028", "BRC-029", "BRC-032", "BRC-033"],
        "scope": "Close of milestone M2 and of the first provider tasks of M3.",
        "check": "`make check`, and comparison of the new schemas with the CLI's output",
        "result": (
            "Passed: formatting, Clippy with warnings denied, locked offline all-target build, "
            "9 unit tests, 128 integration tests, 1 compile-fail doctest and the storage "
            "recovery and corruption checks. Six child entry points were invoked by their "
            "parent tests. The new schemas matched the CLI's output. In the offline budget "
            "example the fourth request was blocked after three charged calls."
        ),
        "backlog": "36 tasks verified, 37 planned.",
        "limits": "The source fingerprint, failed attempts and qualification limits are in the record.",
        "records": ["records/BRC-032-033.md", "records/M2-CLOSEOUT.md"],
    },
    {
        "id": "V-09",
        "date": "2026-11-07",
        "covers": ["BRC-034"],
        "scope": "Close of wave M3-W02.",
        "check": "`make check`, then the provider tests again after a final correction",
        "result": (
            "Full run passed: 9 unit tests, 140 integration tests, 2 compile-fail doctests, "
            "formatting, Clippy with warnings denied, locked offline build and the storage "
            "recovery and corruption checks. After a final correction to the provider output "
            "limit, all 36 provider integration tests (13 of them security tests), both "
            "doctests and the format, Clippy and build checks passed again. Checked-in schemas "
            "matched the CLI's output."
        ),
        "backlog": "37 tasks verified, 36 planned.",
        "limits": (
            "Credentials in the tests are dummy fixture values. HTTP and TLS enforcement and "
            "live providers belong to BRC-030, BRC-031 and BRC-035. The connector contract is "
            "not an operating-system network sandbox. No external API request was made."
        ),
        "records": ["records/BRC-034.md"],
    },
    {
        "id": "V-10",
        "date": "2026-11-07",
        "covers": ["BRC-030", "BRC-031"],
        "scope": "Implementation of wave M3-W03. The tasks are implemented, not verified.",
        "check": "`make check`, and the targeted direct-provider tests",
        "result": (
            "Exit 0: formatting, Clippy with warnings denied on all targets, locked offline "
            "all-target build, 17 unit tests, 152 integration tests, 2 compile-fail doctests "
            "and the storage recovery and corruption checks. Nine ignored child entry points "
            "were driven by their parent tests. Both complete C++ and Rust feature loops "
            "passed. The targeted direct-provider checks passed. All of this applies to the "
            "executable-input fingerprint "
            "`838826149ba44048ba8d85bc4bceea895c19c26bf9413dfc4f65ae9e73922136` over 214 files."
        ),
        "backlog": "37 tasks verified, 2 implemented, 34 planned.",
        "limits": (
            "The wire samples are authored synthetic fixtures, not recordings of a real API. No "
            "real credential was read and no model API request was made. Local conformance "
            "cannot close the live acceptance that both tasks still need."
        ),
        "records": ["records/BRC-030-031.md"],
    },
]

# --- Hand-written text of the three views ----------------------------------------------------------
# {revision} and {date} are filled from the backlog.

GENERATED_NOTE = """\
This file is generated from [tasks.json](tasks.json) (schema `{schema}`, revision
{revision}, dated {date}) by `{generator}`. Do not edit it by hand: change
`tasks.json` and run `python3 -I {generator}`. [README.md](README.md) explains the
backlog, its fields and the generator."""

ORDER_INTRO = """\
# Execution order

**Who this is for:** An engineer or a coding agent who is about to pick the next backlog task, or
who wants to see how far the project has come.

This file lists every task of the Brainiac backlog in the order it can be worked on. After reading
it you can name the tasks that can start now, say what every other task waits for, and see which
milestone the project is in.

{generated_note}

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

{policy_table}
"""

ORDER_STANDS = """\
## Where the work stands

One row per milestone. "First unfinished wave" is the first wave that still has a task that is not
`verified`; a dash means the milestone has none.
"""

ORDER_NOW = """\
## What can start now

These tasks have every dependency `verified` and every milestone before their own closed. A task
that is `implemented` comes first: it is finished by getting the evidence it still lacks, not by
starting something new.
"""

ORDER_GATED = """\
## Ready except for the milestone gate

Every dependency of these tasks is `verified`, and a milestone before their own is not closed.
They start when the milestones in the last column are closed.
"""

ORDER_WAVES = """\
## All waves, in order

One row per task. "Depends on" is the task's `depends_on` list. "Waits for" names what stands
between the task and its start today: dependencies that are not `verified`, and milestones that
must close first. A dash means nothing is in the way: the task is `verified`, or it can start.
"""

ORDER_OUTRO = """\
## What can go wrong

| What you see | What it means | What to do |
|---|---|---|
| A task you want to start has an entry in "Waits for" | A dependency is not `verified`, or an earlier milestone is not closed | Work on the tasks under "What can start now" instead |
| `stale: planning/EXECUTION_ORDER.md` from `python3 -I {generator} --check` | `tasks.json` changed after this file was written | Run `python3 -I {generator}` |
| The generator exits 2 with `backlog check failed` | `tasks.json` breaks a rule, for example a task placed in a wave before one of its dependencies | Fix `tasks.json`; the message names the task. [README.md](README.md) lists the rules |

**Read next:** [README.md](README.md) for the backlog's fields and how to close a task,
[VALIDATION.md](VALIDATION.md) for the acceptance criteria of the task you picked, and
[../docs/roadmap.md](../docs/roadmap.md) for what each milestone delivers.
"""

TRACE_INTRO = """\
# Requirement traceability

**Who this is for:** An engineer or reviewer who needs to know which tasks deliver a product
requirement, how far each requirement and milestone has come, and which evidence record backs a
status.

This file links the three levels of the plan: requirements, milestones and tasks. After reading it
you can start from a requirement and find its tasks and their statuses, start from a milestone and
find its exit criteria and closing evidence, and start from a task and find its requirements and
its evidence record.

{generated_note}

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
"""

TRACE_REQ = """\
## Requirement to tasks

One row per requirement. The three task columns split the requirement's tasks by status. A
requirement is fully delivered when the "Implemented" and "Planned" columns are both empty.
"""

TRACE_MILESTONE = """\
## Milestone to exit criteria, status and evidence

A milestone status is `verified` (closed: every task is verified and the exit criteria were
demonstrated), `in_progress` (at least one task has started) or absent, shown here as "not
started". "Tasks" counts verified / implemented / planned. For a milestone that is not closed the
evidence column lists the records written so far.
"""

TRACE_TASKS = """\
## Task index

One row per task, in identifier order: where it sits, what it serves and where its evidence is.
A task without evidence is `planned`.
"""

TRACE_SCOPE = """\
## What the evidence shows and what it does not

A `verified` task proves its own acceptance criteria and no more. The notes below were recorded
when the tasks were closed. They say which requirements the evidence addresses, what was shown,
and what a reader must not conclude from it. Tasks without a note here state their limits in
their evidence record.
"""

TRACE_OUTRO = """\
## What can go wrong

| What you see | What it means | What to do |
|---|---|---|
| A requirement with tasks only under "Planned" | Nothing of it is built | Do not describe it as a feature; name the task ids when you mention it |
| A task is `verified` and a behaviour you expect is missing | The behaviour is outside the task's acceptance criteria | Read the task's criteria in [VALIDATION.md](VALIDATION.md) and the limits in its record |
| An evidence link opens a record that names a file or command that does not exist | Records are never rewritten; the file or command has moved since | Read [records/README.md](records/README.md) for how to read a record |
| `stale: planning/TRACEABILITY.md` from `python3 -I {generator} --check` | `tasks.json` changed after this file was written | Run `python3 -I {generator}` |

**Read next:** [VALIDATION.md](VALIDATION.md) for the acceptance criteria behind each status,
[../docs/requirements.md](../docs/requirements.md) for the full text of BR-01 to BR-24, and
[records/README.md](records/README.md) for the evidence records.
"""

VALID_INTRO = """\
# Validation

**Who this is for:** A reviewer who checks that a task's status is backed by evidence, and an
engineer about to close a task who needs its acceptance criteria.

This file shows, for every task, the acceptance criteria that define "done", the actions the work
is split into, and the evidence record that backs the status. For milestones it shows the closing
evidence. After reading it you can decide whether a status is justified and know what a new
evidence record must show.

{generated_note}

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
"""

VALID_COUNTS = """\
## Counts
"""

VALID_STRUCT = """\
## Structural checks of the backlog

The generator tests these rules before it writes anything and stops with exit status 2 when one
fails. This file exists, so every rule held for revision {revision} of the backlog.
"""

VALID_MILESTONES = """\
## Milestones: closing evidence

A milestone is closed when its status is `verified`. A closed milestone has a `closed_on` date and
the record that accepted its exit criteria. A milestone that is not closed lists the records
written so far; it has no closing evidence yet.
"""

VALID_RUNS = """\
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
"""

VALID_TASKS = """\
## Tasks: acceptance criteria and evidence

Tasks are grouped by milestone and listed in identifier order. For each task: its status, its
place in the plan, the evidence record, the acceptance criteria, and the actions with their
statuses. A `planned` task has no evidence; its criteria say what a future record must show.
"""

VALID_OUTRO = """\
## What can go wrong

| What you see | What it means | What to do |
|---|---|---|
| A task is `implemented` | It is built and at least one acceptance criterion has no passing evidence | Read "Still needed" under the task; do not start tasks that depend on it |
| A criterion you care about is not mentioned in the record | The record does not back that criterion | Treat the criterion as unproven and say so; do not infer it from the status |
| `backlog check failed` and exit status 2 from the generator | `tasks.json` breaks a structural check | Fix `tasks.json`; each line of the message names the rule and the id |
| `stale: planning/VALIDATION.md` from `python3 -I {generator} --check` | `tasks.json` changed after this file was written | Run `python3 -I {generator}` |
| `warning: ... evidence file ... does not exist` from the generator | A task names a record that is not on disk | Write the record, or correct the path in `tasks.json` |

**Read next:** [records/README.md](records/README.md) for how to read and write an evidence
record, [EXECUTION_ORDER.md](EXECUTION_ORDER.md) to pick the next task, and
[README.md](README.md) for the procedure that closes a task.
"""


class BacklogError(Exception):
    """The backlog cannot be read, or it fails one or more checks."""

    def __init__(self, problems):
        super().__init__("; ".join(problems))
        self.problems = list(problems)


def cell(text):
    """Text made safe for one Markdown table cell."""
    return str(text).replace("|", "\\|").replace("\n", " ")


def table(header, rows):
    lines = ["| " + " | ".join(header) + " |", "|" + "---|" * len(header)]
    for row in rows:
        lines.append("| " + " | ".join(cell(c) for c in row) + " |")
    return "\n".join(lines) + "\n"


def wrap(text, first, rest):
    """One paragraph wrapped at 100 columns, with a prefix on the first and on later lines."""
    return textwrap.fill(
        text,
        width=100,
        initial_indent=first,
        subsequent_indent=rest,
        break_long_words=False,
        break_on_hyphens=False,
    )


def dash(items):
    return ", ".join(items) if items else "—"


def code(status):
    return "`%s`" % status


def milestone_number(mid):
    m = re.fullmatch(r"M(\d+)", mid)
    return int(m.group(1)) if m else None


def record_link(path):
    """A backlog evidence path as a link relative to planning/."""
    rel = path[len("planning/"):]
    return "[%s](%s)" % (rel, rel)


def load_backlog():
    path = os.path.join(REPO, BACKLOG)
    try:
        with open(path, encoding="utf-8") as handle:
            data = json.load(handle)
    except OSError as err:
        raise BacklogError(["cannot read %s: %s" % (BACKLOG, err.strerror)])
    except ValueError as err:
        raise BacklogError(["%s is not valid JSON: %s" % (BACKLOG, err)])
    if not isinstance(data, dict):
        raise BacklogError(["%s: the top level is not a JSON object" % BACKLOG])
    return data


class Backlog:
    """The backlog plus the indexes the views need. Building one runs every structural check."""

    def __init__(self, data):
        problems = []
        if data.get("schema_version") != SCHEMA:
            raise BacklogError(
                ["schema_version is %r; this generator reads %r only" % (data.get("schema_version"), SCHEMA)]
            )
        for key in ("revision", "date", "requirements", "milestones", "tasks", "execution_policy", "execution_waves"):
            if key not in data:
                problems.append("top-level field '%s' is missing" % key)
        if problems:
            raise BacklogError(problems)

        self.data = data
        self.revision = data["revision"]
        self.date = data["date"]
        self.requirements = data["requirements"]
        self.milestones = data["milestones"]
        self.tasks = data["tasks"]
        self.waves = data["execution_waves"]
        self.policy = data["execution_policy"]
        self.checks = []  # (rule, what was counted), for VALIDATION.md

        def unique(kind, ids):
            seen = set()
            for i in ids:
                if i in seen:
                    problems.append("%s id %s appears more than once" % (kind, i))
                seen.add(i)
            return seen

        try:
            req_ids = unique("requirement", [r["id"] for r in self.requirements])
            ms_ids = unique("milestone", [m["id"] for m in self.milestones])
            task_ids = unique("task", [t["id"] for t in self.tasks])
            action_ids = unique("action", [a["id"] for t in self.tasks for a in t["actions"]])
            unique("wave", [w["id"] for w in self.waves])
        except (KeyError, TypeError) as err:
            raise BacklogError(["a requirement, milestone, task, action or wave lacks a field: %s" % err])

        self.task = {t["id"]: t for t in self.tasks}
        self.milestone = {m["id"]: m for m in self.milestones}
        n_actions = len(action_ids)
        self.checks.append((
            "Identifiers are unique",
            "%d requirements, %d milestones, %d tasks, %d actions, %d waves"
            % (len(req_ids), len(ms_ids), len(task_ids), n_actions, len(self.waves)),
        ))

        # References and required fields.
        for t in self.tasks:
            tid = t["id"]
            for key in ("milestone", "title", "status", "depends_on", "requirements", "deliverables", "acceptance", "actions"):
                if key not in t:
                    problems.append("%s: field '%s' is missing" % (tid, key))
            if problems:
                continue
            if t["milestone"] not in ms_ids:
                problems.append("%s: milestone %s does not exist" % (tid, t["milestone"]))
            for r in t["requirements"]:
                if r not in req_ids:
                    problems.append("%s: requirement %s does not exist" % (tid, r))
            for d in t["depends_on"]:
                if d not in task_ids:
                    problems.append("%s: depends on %s, which does not exist" % (tid, d))
                if d == tid:
                    problems.append("%s: depends on itself" % tid)
            for a in t["actions"]:
                if not re.fullmatch(re.escape(tid) + r"-A\d{2}", a["id"]):
                    problems.append("%s: action id %s is not %s-Ann" % (tid, a["id"], tid))
        if problems:
            raise BacklogError(problems)
        self.checks.append((
            "Every milestone, requirement and dependency that a task names exists",
            "%d requirement links, %d dependency links"
            % (sum(len(t["requirements"]) for t in self.tasks), sum(len(t["depends_on"]) for t in self.tasks)),
        ))

        covered = {r for t in self.tasks for r in t["requirements"]}
        for r in self.requirements:
            if r["id"] not in covered:
                problems.append("requirement %s has no task" % r["id"])
        self.checks.append(("Every requirement has at least one task", "%d of %d" % (len(covered), len(req_ids))))

        for t in self.tasks:
            if not t["requirements"]:
                problems.append("%s: names no requirement" % t["id"])
            if not t["deliverables"]:
                problems.append("%s: has no deliverable" % t["id"])
            if len(t["acceptance"]) < 2:
                problems.append("%s: has fewer than two acceptance criteria" % t["id"])
            if not t["actions"]:
                problems.append("%s: has no action" % t["id"])
        self.checks.append((
            "Every task has a requirement, a deliverable, an action and two or more acceptance criteria",
            "%d acceptance criteria in %d tasks" % (sum(len(t["acceptance"]) for t in self.tasks), len(self.tasks)),
        ))

        # Statuses.
        for t in self.tasks:
            tid, status = t["id"], t["status"]
            actions = [a["status"] for a in t["actions"]]
            evidence = t.get("evidence", [])
            if status not in TASK_STATUSES:
                problems.append("%s: status %r is not one of %s" % (tid, status, ", ".join(TASK_STATUSES)))
                continue
            for a in t["actions"]:
                if a["status"] not in TASK_STATUSES:
                    problems.append("%s: status %r is not one of %s" % (a["id"], a["status"], ", ".join(TASK_STATUSES)))
            if status == "verified" and any(s != "verified" for s in actions):
                problems.append("%s: is verified but has an action that is not" % tid)
            if status == "planned" and any(s != "planned" for s in actions):
                problems.append("%s: is planned but has an action that is not" % tid)
            if status == "implemented" and any(s == "planned" for s in actions):
                problems.append("%s: is implemented but has a planned action" % tid)
            if status != "planned" and not evidence:
                problems.append("%s: is %s but names no evidence record" % (tid, status))
            if status == "planned" and evidence:
                problems.append("%s: is planned but names an evidence record" % tid)
            for e in evidence:
                if not (isinstance(e, str) and e.startswith(RECORDS_PREFIX) and e.endswith(".md")):
                    problems.append("%s: evidence %r is not a Markdown file under %s" % (tid, e, RECORDS_PREFIX))
            if status != "planned":
                for d in t["depends_on"]:
                    if self.task[d]["status"] != "verified":
                        problems.append("%s: is %s but its dependency %s is not verified" % (tid, status, d))
        self.checks.append((
            "A verified task has only verified actions; a planned task has only planned actions; "
            "an implemented task has no planned action",
            "%d tasks, %d actions" % (len(self.tasks), n_actions),
        ))
        self.checks.append((
            "A task that is implemented or verified names an evidence record under planning/records/, "
            "and a planned task names none",
            "%d tasks with evidence" % sum(1 for t in self.tasks if t.get("evidence")),
        ))
        self.checks.append((
            "A task that is implemented or verified has only verified dependencies",
            "%d such tasks" % sum(1 for t in self.tasks if t["status"] != "planned"),
        ))

        # Dependency cycles (depth-first search, three colours).
        state = {}

        def visit(tid, trail):
            state[tid] = 1
            for d in self.task[tid]["depends_on"]:
                if state.get(d) == 1:
                    problems.append("dependency cycle: %s" % " -> ".join(trail + [tid, d]))
                elif d not in state:
                    visit(d, trail + [tid])
            state[tid] = 2

        for t in self.tasks:
            if t["id"] not in state:
                visit(t["id"], [])
        self.checks.append(("The dependency graph has no cycle", "%d tasks" % len(self.tasks)))

        # Waves.
        self.wave_of = {}
        self.wave_index = {}
        for index, w in enumerate(self.waves):
            if w.get("milestone") not in ms_ids:
                problems.append("wave %s: milestone %s does not exist" % (w["id"], w.get("milestone")))
            for tid in w["tasks"]:
                if tid not in task_ids:
                    problems.append("wave %s: task %s does not exist" % (w["id"], tid))
                    continue
                if tid in self.wave_of:
                    problems.append("%s: is in wave %s and in wave %s" % (tid, self.wave_of[tid], w["id"]))
                self.wave_of[tid] = w["id"]
                self.wave_index[tid] = index
                if self.task[tid]["milestone"] != w.get("milestone"):
                    problems.append(
                        "%s: is a task of %s but wave %s belongs to %s"
                        % (tid, self.task[tid]["milestone"], w["id"], w.get("milestone"))
                    )
        for t in self.tasks:
            if t["id"] not in self.wave_of:
                problems.append("%s: is in no wave" % t["id"])
        if not problems:
            for t in self.tasks:
                for d in t["depends_on"]:
                    if self.wave_index[d] >= self.wave_index[t["id"]]:
                        problems.append(
                            "%s: is in wave %s, not after its dependency %s in wave %s"
                            % (t["id"], self.wave_of[t["id"]], d, self.wave_of[d])
                        )
        self.checks.append((
            "Every task is in exactly one wave, and the wave belongs to the task's milestone",
            "%d tasks in %d waves" % (len(self.tasks), len(self.waves)),
        ))
        self.checks.append((
            "Every dependency of a task is in an earlier wave than the task",
            "%d dependency links" % sum(len(t["depends_on"]) for t in self.tasks),
        ))

        # Milestones.
        for m in self.milestones:
            mid = m["id"]
            for key in ("title", "exit_criteria"):
                if key not in m:
                    problems.append("milestone %s: field '%s' is missing" % (mid, key))
            status = m.get("status")
            statuses = [t["status"] for t in self.tasks if t["milestone"] == mid]
            if status is not None and status not in MILESTONE_STATUSES:
                problems.append("milestone %s: status %r is not one of %s" % (mid, status, ", ".join(MILESTONE_STATUSES)))
            if not statuses:
                problems.append("milestone %s: has no task" % mid)
            if status == "verified":
                if any(s != "verified" for s in statuses):
                    problems.append("milestone %s: is verified but has a task that is not" % mid)
                if not m.get("closed_on"):
                    problems.append("milestone %s: is verified but has no closed_on date" % mid)
                if not m.get("evidence"):
                    problems.append("milestone %s: is verified but names no evidence record" % mid)
            if status is None and any(s != "planned" for s in statuses):
                problems.append("milestone %s: has no status but has a task that is not planned" % mid)
            if status == "in_progress" and all(s == "planned" for s in statuses):
                problems.append("milestone %s: is in_progress but every task is planned" % mid)
            if status == "in_progress" and statuses and all(s == "verified" for s in statuses) and m.get("closed_on"):
                problems.append("milestone %s: has a closed_on date but is in_progress" % mid)
            for e in m.get("evidence", []):
                if not (isinstance(e, str) and e.startswith(RECORDS_PREFIX) and e.endswith(".md")):
                    problems.append("milestone %s: evidence %r is not a Markdown file under %s" % (mid, e, RECORDS_PREFIX))
            if milestone_number(mid) is None:
                gate = SIDE_MILESTONE_GATE.get(mid)
                if gate is None:
                    problems.append("milestone %s: %s has no gate for it in SIDE_MILESTONE_GATE" % (mid, GENERATOR))
                elif gate not in ms_ids:
                    problems.append("milestone %s: its gate %s in %s does not exist" % (mid, gate, GENERATOR))
        self.checks.append((
            "A verified milestone has only verified tasks, a closing date and an evidence record; "
            "a milestone without a status has only planned tasks",
            "%d milestones" % len(self.milestones),
        ))

        # The constants of this file must still describe the backlog.
        for tid, _text in OPEN_ITEMS.items():
            if tid not in task_ids:
                problems.append("%s: OPEN_ITEMS names %s, which is not a task" % (GENERATOR, tid))
            elif self.task[tid]["status"] == "verified":
                problems.append("%s: OPEN_ITEMS has an entry for %s, which is verified; delete the entry" % (GENERATOR, tid))
        for tid, note in SCOPE_NOTES.items():
            if tid not in task_ids:
                problems.append("%s: SCOPE_NOTES names %s, which is not a task" % (GENERATOR, tid))
                continue
            for r in note["requirements"]:
                if r not in self.task[tid]["requirements"]:
                    problems.append("%s: SCOPE_NOTES for %s names %s, which the task does not list" % (GENERATOR, tid, r))
        for run in RECORDED_RUNS:
            for cid in run["covers"]:
                if cid not in task_ids and cid not in ms_ids:
                    problems.append("%s: RECORDED_RUNS %s covers %s, which is not a task or milestone" % (GENERATOR, run["id"], cid))

        if problems:
            raise BacklogError(problems)

    # --- derived facts -----------------------------------------------------------------------------

    def tasks_of(self, mid):
        return [t for t in self.tasks if t["milestone"] == mid]

    def counts(self, tasks):
        return tuple(sum(1 for t in tasks if t["status"] == s) for s in TASK_STATUSES)

    def milestone_status(self, mid):
        return self.milestone[mid].get("status")

    def milestone_status_text(self, mid):
        status = self.milestone_status(mid)
        return code(status) if status else "not started"

    def gate(self, mid):
        """Milestones that must be verified before a task of `mid` may start."""
        number = milestone_number(mid)
        if number is None:
            return [SIDE_MILESTONE_GATE[mid]]
        earlier = [m["id"] for m in self.milestones if milestone_number(m["id"]) is not None and milestone_number(m["id"]) < number]
        return sorted(earlier, key=milestone_number)

    def open_gates(self, mid):
        return [g for g in self.gate(mid) if self.milestone_status(g) != "verified"]

    def unverified_deps(self, task):
        return [d for d in task["depends_on"] if self.task[d]["status"] != "verified"]

    def waits_for(self, task):
        """What stands between a task and its start, as text for a table cell."""
        if task["status"] == "verified":
            return "—"
        parts = []
        deps = self.unverified_deps(task)
        gates = self.open_gates(task["milestone"])
        if deps:
            parts.append(", ".join(deps))
        if gates:
            parts.append("milestone%s %s" % ("s" if len(gates) > 1 else "", ", ".join(gates)))
        if task["status"] == "implemented":
            parts.append("its own verification")
        return "; ".join(parts) if parts else "—"

    def first_unfinished_wave(self, mid):
        for w in self.waves:
            if w["milestone"] == mid and any(self.task[t]["status"] != "verified" for t in w["tasks"]):
                return w["id"]
        return "—"

    def runs_for(self, ident):
        return [run["id"] for run in RECORDED_RUNS if ident in run["covers"]]

    def note(self):
        return GENERATED_NOTE.format(schema=SCHEMA, revision=self.revision, date=self.date, generator=GENERATOR)


# --- the three views -------------------------------------------------------------------------------


def render_execution_order(b):
    out = []
    policy = table(["Policy field", "Text in the backlog"], [(code(k), v) for k, v in b.policy.items()]).rstrip("\n")
    out.append(ORDER_INTRO.format(generated_note=b.note(), policy_table=policy))

    out.append(ORDER_STANDS)
    rows = []
    for m in b.milestones:
        v, i, p = b.counts(b.tasks_of(m["id"]))
        rows.append((m["id"], m["title"], b.milestone_status_text(m["id"]), v, i, p, b.first_unfinished_wave(m["id"])))
    v, i, p = b.counts(b.tasks)
    rows.append(("All", "%d tasks" % len(b.tasks), code(b.data.get("status", "")) if b.data.get("status") else "—", v, i, p, ""))
    out.append(table(["Milestone", "Title", "Status", "Verified", "Implemented", "Planned", "First unfinished wave"], rows))

    startable, gated = [], []
    for t in sorted(b.tasks, key=lambda t: (b.wave_index[t["id"]], t["id"])):
        if t["status"] == "verified" or b.unverified_deps(t):
            continue
        (gated if b.open_gates(t["milestone"]) else startable).append(t)
    startable.sort(key=lambda t: (t["status"] != "implemented", b.wave_index[t["id"]], t["id"]))

    out.append(ORDER_NOW)
    if startable:
        rows = []
        for t in startable:
            if t["status"] == "implemented":
                todo = "Finish verification. " + OPEN_ITEMS.get(t["id"], "Its evidence record says what is missing.")
            else:
                todo = "Start. Every dependency is verified."
            rows.append((t["id"], t["title"], b.wave_of[t["id"]], code(t["status"]), todo))
        out.append(table(["Task", "Title", "Wave", "Status", "What to do"], rows))
    else:
        out.append("No task can start: every unfinished task waits for a dependency or a milestone.\n")

    out.append(ORDER_GATED)
    if gated:
        rows = [(t["id"], t["title"], b.wave_of[t["id"]], ", ".join(b.open_gates(t["milestone"]))) for t in gated]
        out.append(table(["Task", "Title", "Wave", "Milestones that must close first"], rows))
    else:
        out.append("None.\n")

    out.append(ORDER_WAVES)
    rows = []
    for w in b.waves:
        for tid in w["tasks"]:
            t = b.task[tid]
            rows.append((w["id"], tid, t["title"], code(t["status"]), dash(t["depends_on"]), b.waits_for(t)))
    out.append(table(["Wave", "Task", "Title", "Status", "Depends on", "Waits for"], rows))

    out.append(ORDER_OUTRO.format(generator=GENERATOR))
    return "\n".join(out)


def render_traceability(b):
    out = [TRACE_INTRO.format(generated_note=b.note())]

    out.append(TRACE_REQ)
    rows = []
    for r in b.requirements:
        tasks = [t for t in b.tasks if r["id"] in t["requirements"]]
        by = {s: [t["id"] for t in tasks if t["status"] == s] for s in TASK_STATUSES}
        rows.append((
            r["id"], r["title"], "%d of %d verified" % (len(by["verified"]), len(tasks)),
            dash(by["verified"]), dash(by["implemented"]), dash(by["planned"]),
        ))
    out.append(table(["Requirement", "Title", "Progress", "Verified", "Implemented", "Planned"], rows))

    out.append(TRACE_MILESTONE)
    rows = []
    for m in b.milestones:
        v, i, p = b.counts(b.tasks_of(m["id"]))
        rows.append((
            m["id"], m["title"], b.milestone_status_text(m["id"]), m.get("closed_on", "—"),
            "%d / %d / %d" % (v, i, p), m["exit_criteria"],
            dash([record_link(e) for e in m.get("evidence", [])]),
        ))
    out.append(table(["Milestone", "Title", "Status", "Closed on", "Tasks", "Exit criteria", "Evidence"], rows))

    out.append(TRACE_TASKS)
    rows = []
    for t in sorted(b.tasks, key=lambda t: t["id"]):
        rows.append((
            t["id"], t["title"], t["milestone"], b.wave_of[t["id"]], code(t["status"]),
            ", ".join(t["requirements"]), dash([record_link(e) for e in t.get("evidence", [])]),
        ))
    out.append(table(["Task", "Title", "Milestone", "Wave", "Status", "Requirements", "Evidence"], rows))

    out.append(TRACE_SCOPE)
    rows = []
    for tid in sorted(SCOPE_NOTES):
        note = SCOPE_NOTES[tid]
        t = b.task[tid]
        rows.append((
            tid, code(t["status"]), ", ".join(note["requirements"]), note["shows"], note["does_not_show"],
            dash([record_link(e) for e in t.get("evidence", [])]),
        ))
    out.append(table(["Task", "Status", "Requirements addressed", "What the evidence shows", "What it does not show", "Record"], rows))

    out.append(TRACE_OUTRO.format(generator=GENERATOR))
    return "\n".join(out)


def render_validation(b):
    out = [VALID_INTRO.format(generated_note=b.note())]

    out.append(VALID_COUNTS)
    actions = [a for t in b.tasks for a in t["actions"]]
    rows = []
    for s in TASK_STATUSES:
        rows.append((code(s), sum(1 for t in b.tasks if t["status"] == s), sum(1 for a in actions if a["status"] == s)))
    rows.append(("Total", len(b.tasks), len(actions)))
    out.append(table(["Status", "Tasks", "Actions"], rows))

    out.append(VALID_STRUCT.format(revision=b.revision))
    out.append(table(["Rule", "Checked on"], b.checks))

    out.append(VALID_MILESTONES)
    rows = []
    for m in b.milestones:
        mid = m["id"]
        v, i, p = b.counts(b.tasks_of(mid))
        evidence = [record_link(e) for e in m.get("evidence", [])]
        if b.milestone_status(mid) == "verified":
            closing, so_far = dash(evidence), "—"
        else:
            closing, so_far = "none yet", dash(evidence)
        rows.append((
            mid, b.milestone_status_text(mid), m.get("closed_on", "—"), "%d / %d / %d" % (v, i, p),
            m["exit_criteria"], closing, so_far, dash(b.runs_for(mid)),
        ))
    out.append(table(
        ["Milestone", "Status", "Closed on", "Tasks verified / implemented / planned", "Exit criteria",
         "Closing evidence", "Records so far", "Recorded run"],
        rows,
    ))

    out.append(VALID_RUNS)
    for run in RECORDED_RUNS:
        out.append("### %s — %s — %s\n" % (run["id"], run["date"], dash(run["covers"]) if run["covers"] else "the backlog"))
        lines = [
            wrap("Scope: " + run["scope"], "- ", "  "),
            wrap("Check: " + run["check"], "- ", "  "),
            wrap("Result: " + run["result"], "- ", "  "),
            wrap("Backlog at that time: " + run["backlog"], "- ", "  "),
            wrap("Limits: " + run["limits"], "- ", "  "),
            wrap("Record: " + (", ".join("[%s](%s)" % (r, r) for r in run["records"]) if run["records"] else "none; this entry is the record."), "- ", "  "),
        ]
        out.append("\n".join(lines) + "\n")

    out.append(VALID_TASKS)
    for m in b.milestones:
        mid = m["id"]
        out.append("### %s — %s\n" % (mid, m["title"]))
        out.append(wrap("Status: %s. Exit criteria: %s" % (b.milestone_status_text(mid), m["exit_criteria"]), "", "") + "\n")
        for t in sorted(b.tasks_of(mid), key=lambda t: t["id"]):
            tid = t["id"]
            out.append("#### %s — %s\n" % (tid, t["title"]))
            evidence = [record_link(e) for e in t.get("evidence", [])]
            lines = [
                "- Status: %s" % code(t["status"]),
                wrap("Plan: milestone %s, wave %s; requirements %s; depends on %s"
                     % (mid, b.wave_of[tid], ", ".join(t["requirements"]), dash(t["depends_on"]) if t["depends_on"] else "nothing"), "- ", "  "),
                wrap("Evidence: " + (", ".join(evidence) if evidence else "none; the task is `planned`"), "- ", "  "),
            ]
            runs = b.runs_for(tid)
            if runs:
                lines.append("- Recorded run: %s" % ", ".join(runs))
            if tid in OPEN_ITEMS:
                lines.append(wrap("Still needed: " + OPEN_ITEMS[tid], "- ", "  "))
            out.append("\n".join(lines) + "\n")
            out.append("Acceptance criteria:\n")
            out.append("\n".join(wrap(c, "%d. " % n, "   ") for n, c in enumerate(t["acceptance"], 1)) + "\n")
            out.append("Actions:\n")
            out.append("\n".join(wrap("`%s` (%s): %s" % (a["id"], code(a["status"]), a["description"]), "- ", "  ") for a in t["actions"]) + "\n")

    out.append(VALID_OUTRO.format(generator=GENERATOR))
    return "\n".join(out)


VIEWS = (
    ("planning/EXECUTION_ORDER.md", render_execution_order),
    ("planning/TRACEABILITY.md", render_traceability),
    ("planning/VALIDATION.md", render_validation),
)


def missing_evidence(b):
    paths = []
    for owner in list(b.tasks) + list(b.milestones):
        for e in owner.get("evidence", []):
            if e not in paths and not os.path.isfile(os.path.join(REPO, e)):
                paths.append(e)
    return paths


def main(argv):
    if argv not in ([], ["--check"]):
        sys.stderr.write("usage: python3 -I %s [--check]\n" % GENERATOR)
        return 2
    check_only = argv == ["--check"]
    try:
        backlog = Backlog(load_backlog())
    except BacklogError as err:
        sys.stderr.write("backlog check failed (%s): no file was written\n" % BACKLOG)
        for problem in err.problems:
            sys.stderr.write("   x   %s\n" % problem)
        return 2

    for path in missing_evidence(backlog):
        sys.stderr.write("warning: %s names evidence file %s, which does not exist\n" % (BACKLOG, path))

    stale = 0
    for rel, render in VIEWS:
        text = render(backlog)
        if not text.endswith("\n"):
            text += "\n"
        path = os.path.join(REPO, rel)
        try:
            with open(path, encoding="utf-8", newline="") as handle:
                on_disk = handle.read()
        except OSError:
            on_disk = None
        if check_only:
            if on_disk != text:
                stale += 1
                print("stale: %s%s" % (rel, "" if on_disk is not None else " (the file does not exist)"))
            continue
        if on_disk == text:
            print("unchanged: %s" % rel)
            continue
        temporary = path + ".tmp"
        with open(temporary, "w", encoding="utf-8", newline="\n") as handle:
            handle.write(text)
        os.replace(temporary, path)
        print("wrote: %s (%d lines)" % (rel, text.count("\n")))

    if check_only:
        if stale:
            print("planning views: %d of %d differ from %s; run: python3 -I %s" % (stale, len(VIEWS), BACKLOG, GENERATOR))
            return 1
        print("planning views: %d files match %s (revision %s)" % (len(VIEWS), BACKLOG, backlog.revision))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
