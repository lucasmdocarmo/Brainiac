# The backlog

**Who this is for:** An engineer or a coding agent who needs to know what is built, what comes
next, or how to close a task so that its status can be trusted.

This document explains how Brainiac's work is planned and tracked. It covers the one file that
holds the plan, every field of that file, the three statuses and what each one requires, the
milestones, and the three Markdown views that are generated from the file. After reading it you
can pick the next task, close a task with evidence, and regenerate the views.

## The idea in one paragraph

The plan lives in one JSON file, [tasks.json](tasks.json). Everything else in this folder is
either generated from that file or is evidence that the file points to. Nobody edits a status in a
Markdown file: you change `tasks.json`, run one script, and the Markdown follows.

```text
planning/
  tasks.json            the backlog: the single source of truth
  EXECUTION_ORDER.md    generated: which task comes when, and what can start now
  TRACEABILITY.md       generated: requirement -> tasks, milestone -> exit criteria and evidence
  VALIDATION.md         generated: per task, the acceptance criteria and the evidence behind them
  records/              evidence records, written when a task or milestone was closed
eng/gen-planning-views.py   the script that writes the three generated files
```

## Terms

| Term | Meaning |
|---|---|
| Engine | The `brainiac` command-line program and its library, in `src/`. |
| Kit | The rules, skills, slash commands, agents and hooks for coding agents, in `kit/`. |
| Backlog | The file `tasks.json`. Its schema name is `brainiac-backlog/v2`; it is at revision 3. It plans the work on both the engine and the kit. |
| Requirement | Something the product must do, with an identifier `BR-01` to `BR-24`. The full text is in [../docs/requirements.md](../docs/requirements.md). |
| Task | One unit of work with an identifier `BRC-001` to `BRC-077`. The number is a name. It says nothing about order. |
| Action | A numbered step inside a task, for example `BRC-015-A01`. Actions say how the work is split. |
| Acceptance criterion | One observable check a task must pass. The criteria are the definition of "done" for the task. |
| Status | One of `planned`, `implemented`, `verified`. See [The three statuses](#the-three-statuses). |
| Evidence record | A Markdown file under [records/](records/README.md) that names what was run for a task and what it returned. |
| Dependency | A task that must be `verified` before another task starts. |
| Milestone | A group of tasks that ends in one result you can demonstrate: `M0` to `M7` for the engine, `K1` for the kit. A milestone is closed when its status is `verified`. |
| Exit criteria | The sentence that says what must be demonstrated before a milestone is closed. |
| Wave | A group of tasks of one milestone that do not depend on each other, for example `M2-W04`. Waves are listed in the order they can be worked. |
| View | One of the three generated Markdown files. |

## Why one file and generated views

A plan written in several hand-edited documents drifts. One document says a task is done, another
still lists it as next, and a reader cannot tell which is right. The cost is real: someone starts
a task whose dependency was never verified, or describes a planned feature as built.

Brainiac avoids this with two rules:

1. **One source.** A fact about the plan (a status, a dependency, an acceptance criterion) is
   stored once, in `tasks.json`.
2. **A status needs evidence.** A task is `verified` only when a record under `records/` shows
   that its acceptance criteria were checked and passed. A model's summary, a passing build of
   something else, or a plan on paper is not evidence.

The script `eng/gen-planning-views.py` enforces the first rule mechanically. It checks the file,
writes the views, and in `--check` mode fails when a view on disk no longer matches the file.
`make check-kit` runs that check, so a stale view fails the repository's gate.

## The fields of tasks.json

### Top level

| Field | Type | Meaning |
|---|---|---|
| `schema_version` | string | `brainiac-backlog/v2`. The generator refuses any other value. |
| `product` | string | `Brainiac`. |
| `status` | string | Status of the plan as a whole: `in_progress`. Work has started and tasks remain. |
| `date` | string | Date of the current revision, `YYYY-MM-DD`. |
| `revision` | integer | Number of the current revision of the plan: 3. It goes up when the plan's scope changes (tasks, requirements, milestones or waves are added or removed). A status change does not change it. |
| `requirements` | array | The product requirements. See below. |
| `milestones` | array | The milestones. See below. |
| `tasks` | array | The tasks. See below. |
| `execution_policy` | object | Four sentences that state the rules for ordering and progress. See below. |
| `execution_waves` | array | Every task, grouped into waves in the order they can be worked. See below. |

### requirements

Each entry is one product requirement.

| Field | Meaning |
|---|---|
| `id` | `BR-nn`. Tasks refer to it. |
| `title` | A short name, for example "Persistence and recovery". The full statement is in [../docs/requirements.md](../docs/requirements.md). |

### milestones

Each entry is one milestone.

| Field | Meaning |
|---|---|
| `id` | `M0` to `M7`, or `K1`. |
| `title` | A short name. |
| `exit_criteria` | What must be demonstrated before the milestone is closed. |
| `status` | `verified` (closed), `in_progress` (at least one task has started), or absent (no task has started; the views show "not started"). |
| `closed_on` | Date the milestone was closed. Present only when `status` is `verified`. |
| `evidence` | Paths of evidence records. For a closed milestone this is the record that accepted the exit criteria. For a milestone in progress it lists records written so far. |

This is the entry for M2:

```console
$ jq '.milestones[2]' planning/tasks.json
{
  "id": "M2",
  "title": "Complete offline engineering loop",
  "exit_criteria": "A scripted model completes and repairs one C++ and one Rust feature with real build/test results, independent review, cancellation and restart recovery.",
  "status": "verified",
  "evidence": [
    "planning/records/M2-CLOSEOUT.md"
  ],
  "closed_on": "2026-11-07"
}
```

### tasks

Each entry is one task.

| Field | Meaning |
|---|---|
| `id` | `BRC-nnn`. Stable: an identifier is never reused or renumbered. |
| `milestone` | The milestone the task belongs to. |
| `title` | What the task does, in one line. |
| `status` | `planned`, `implemented` or `verified`. |
| `priority` | How the task relates to its milestone. Every task has `required-for-milestone`: the milestone cannot close without it. |
| `depends_on` | Identifiers of the tasks that must be `verified` before this one starts. May be empty. |
| `requirements` | Identifiers of the requirements the task contributes to. At least one. |
| `deliverables` | What the task leaves behind: code, a schema, a document. At least one. |
| `acceptance` | The acceptance criteria. At least two. Each is a check with an observable result. |
| `actions` | The steps of the task. See below. |
| `evidence` | Paths of the evidence records for the task. Absent while the task is `planned`; required once it is `implemented` or `verified`. |

### actions

Each task has one or more actions; the tasks of this backlog have two to five. An action is the
smallest unit that carries a status.

| Field | Meaning |
|---|---|
| `id` | The task's identifier, then `-A` and two digits: `BRC-016-A02`. |
| `description` | What to do, in one sentence. |
| `status` | `planned`, `implemented` or `verified`. |

Actions and acceptance criteria answer different questions. Actions say **how the work is
split**. Acceptance criteria say **how the result is judged**. A task with every action finished
and a failing criterion is not `verified`.

This is one complete task:

```console
$ jq '.tasks[] | select(.id == "BRC-016")' planning/tasks.json
{
  "id": "BRC-016",
  "milestone": "M1",
  "title": "Implement revision-checked patch proposals and application",
  "status": "verified",
  "priority": "required-for-milestone",
  "depends_on": [
    "BRC-009",
    "BRC-011",
    "BRC-012",
    "BRC-014"
  ],
  "requirements": [
    "BR-09",
    "BR-12"
  ],
  "deliverables": [
    "Patch schema, validation, application result and conflict diagnostics"
  ],
  "acceptance": [
    "Stale file digests, forbidden paths, symlink escapes and oversized patches fail before mutation.",
    "Multi-file interruption has a documented recovery path; recorded before/after digests reconcile partial application."
  ],
  "actions": [
    {
      "id": "BRC-016-A01",
      "description": "Validate patch paths and expected file digests before mutation.",
      "status": "verified"
    },
    {
      "id": "BRC-016-A02",
      "description": "Apply patches in the isolated workspace and record conflicts, resulting diffs and candidate identity.",
      "status": "verified"
    }
  ],
  "evidence": [
    "planning/records/BRC-015-016.md"
  ]
}
```

Read it like this: BRC-016 belongs to M1. It could start once BRC-009, BRC-011, BRC-012 and
BRC-014 were verified. It is judged by two criteria. Both of its actions are verified, and the
record `records/BRC-015-016.md` (shared with BRC-015) holds the checks that were run.

### execution_policy

Four sentences that the rest of the plan follows. They are text for people; the generator restates
the first two as checks.

| Field | What it says |
|---|---|
| `order` | Engine milestones go in the order M0 to M7. Inside a milestone, dependencies decide the order. K1 (the kit) needs nothing from the engine after M1 and runs beside the engine milestones. |
| `readiness` | A task may start when all of its dependencies are verified and the milestones before its own are closed. A planned action gives nobody permission to act. |
| `progress` | Evidence is recorded before a status is changed. Failed checks and checks that could not run are kept, not removed. |
| `scope` | The plan covers local development. An operation outside the machine (publishing, deploying, calling a paid service) needs its own authorization. |

### execution_waves

Each entry is one wave. The array is in working order.

| Field | Meaning |
|---|---|
| `id` | The milestone, then `-W` and two digits: `M2-W04`. |
| `milestone` | The milestone the wave belongs to. |
| `tasks` | Identifiers of the tasks in the wave. They do not depend on each other. |

```console
$ jq -r '.execution_waves[] | select(.milestone == "K1") | "\(.id): \(.tasks | join(", "))"' planning/tasks.json
K1-W01: BRC-074
K1-W02: BRC-075, BRC-076
K1-W03: BRC-077
```

Every task appears in exactly one wave, and every dependency of a task is in an earlier wave. A
wave permits independent work on its tasks. It does not ask for several writers or agents at once.

## The three statuses

A status is a claim about evidence. Each one has a precise meaning and a precise requirement.

| Status | Meaning | What it requires | What it permits |
|---|---|---|---|
| `planned` | The task is described and nothing about it is accepted as done. Work may be under way; the backlog does not record that. | Every action is `planned`. No `evidence` field. | Nothing. A task that depends on it cannot start. |
| `implemented` | The deliverables exist and the checks that could be run passed. At least one acceptance criterion has no passing evidence yet. | No action is `planned`. An evidence record that states what was checked and names what is still missing. Every dependency is `verified`. | Nothing more than `planned`. A task that depends on it still cannot start. |
| `verified` | Every acceptance criterion was checked and passed, on a state of the source that the record identifies. | Every action is `verified`. An evidence record. Every dependency is `verified`. | Tasks that depend on it may start. |

Two tasks show why `implemented` exists. BRC-030 and BRC-031 are the adapters for the GPT and
Claude APIs. Their code is written and their local tests pass. One of their acceptance criteria
asks for a small live test against a real account, and that test has not been run. Calling them
`verified` would be false; calling them `planned` would hide that the code exists. `implemented`
says exactly what is true, and BRC-035, which depends on both, stays blocked.

Rules that hold for every status change:

- **Evidence first.** Write the record, then change the status.
- **A failed check leaves the status where it is.** Nobody replaces a failed check with a passing
  substitute, weakens a criterion so that it passes, or marks a check that could not run as passed.
- **Only `verified` satisfies a dependency.**
- **A record is not rewritten.** A new attempt gets a new record or a dated addition.

An evidence record also has an "Outcome" line. That line may use more words (`in_progress`,
`blocked`, `failed`, `unsupported`) because it describes one attempt. The backlog uses the three
statuses above and nothing else: a failed or blocked attempt leaves the task `planned` or
`implemented`, and the record explains why.

A milestone has its own, simpler status: `verified` when every task is verified and its exit
criteria were demonstrated, `in_progress` when at least one task has started, and no `status`
field at all before that.

## The milestones

A milestone is a gate, not a date. The plan gives no calendar estimates.

| Milestone | Title | Tasks | What it delivers |
|---|---|---|---|
| M0 | Foundation contracts and feasibility | BRC-001 to 006, 067, 073 | The CLI skeleton, the typed machine protocol, experiments that prove the storage and process-supervision design, the first checks, and the accepted foundation decisions. |
| M1 | Controlled local actions | BRC-007 to 016, 068 | Validation of a project description, inspection of a target repository, isolated workspaces, policy, the action journal, the patch and command executors, and the skill package contract. |
| M2 | Complete offline engineering loop | BRC-017 to 028, 069, 070 | One complete feature loop on a C++ and on a Rust project with a scripted (offline, deterministic) reasoning backend: real builds and tests, repair, review, cancellation, completion and export. |
| M3 | Claude and GPT live backends | BRC-029 to 035 | The provider contract, credentials, budgets, context selection, and the two adapters that talk to real model APIs. |
| M4 | Engineering skills, roles and broader workflows | BRC-036 to 043, 071 | Configurable agent roles, evaluated skills, and workflows for architecture, design, proofs of concept, defects and refactoring. |
| M5 | Measured performance engineering | BRC-044 to 049 | Benchmark and profiling adapters and an optimisation workflow that is driven by measurements. |
| M6 | Client integrations and deployment | BRC-050 to 057 | Integration with a client's source control, services, CI and infrastructure; release artifacts; deployment planning, apply and recovery. |
| M7 | Host integrations and beta hardening | BRC-058 to 066, 072 | Optional use from other coding-agent hosts and through the Model Context Protocol (MCP), skill export, packaging, an adversarial test suite and the beta qualification. |
| K1 | One kit for C++ and Rust | BRC-074 to 077 | One kit tree for both languages, CLI commands that install and check it, engine manifests for the kit's skills, and provenance for adapted content. |

The exact exit criteria and the current status of each milestone are in
[TRACEABILITY.md](TRACEABILITY.md). [../docs/roadmap.md](../docs/roadmap.md) describes the
milestones in prose.

Two ordering rules apply:

- Engine milestones are worked in the order M0 to M7. A task of M4 starts only when M0 to M3 are
  closed.
- K1 runs beside the engine milestones. Its tasks need M1 closed and nothing later.

## Find out where the work stands

The fastest way is to open [EXECUTION_ORDER.md](EXECUTION_ORDER.md) and read "Where the work
stands". To ask the file directly, count the tasks by status:

```console
$ jq -r '.tasks | group_by(.status)[] | "\(.[0].status)\t\(length)"' planning/tasks.json
implemented	2
planned	37
verified	38
```

List the tasks that have one status:

```console
$ jq -r '.tasks[] | select(.status == "implemented") | "\(.id)  \(.milestone)  \(.title)"' planning/tasks.json
BRC-030  M3  Implement GPT direct API adapter
BRC-031  M3  Implement Claude direct API adapter
```

The same count without `jq`:

```console
$ python3 -I -c 'import json,collections; print(collections.Counter(t["status"] for t in json.load(open("planning/tasks.json"))["tasks"]))'
Counter({'verified': 38, 'planned': 37, 'implemented': 2})
```

These outputs are from revision 3 of the backlog, dated 2026-12-14. Yours differ once a task has
been closed.

## Pick the next task

1. Open [EXECUTION_ORDER.md](EXECUTION_ORDER.md) and go to "What can start now". The table lists
   every task whose dependencies are all `verified` and whose earlier milestones are closed.
2. Take an `implemented` task before a `planned` one. It is finished by getting the evidence it
   lacks. The table says what is missing.
3. If the task you wanted is not in that table, find it under "All waves, in order". The "Waits
   for" column names the dependencies and milestones that block it. Work on those instead. Do not
   start a blocked task, and do not change a status to unblock one.
4. Read the task's acceptance criteria in [VALIDATION.md](VALIDATION.md) before you write code.
   They are what your evidence record must show.
5. Read the evidence records of the task's dependencies. They state the limits of what you are
   building on.

At revision 3 the table holds four tasks: BRC-030 and BRC-031 (finish verification), and BRC-075
and BRC-076 (start).

## Close a task: record the evidence and change the status

Follow these steps in order. The order matters: the evidence exists before the status says so.

1. **Run the acceptance checks.** Run every criterion of the task, including the failure paths.
   Keep the exact commands and their results.
2. **Write the evidence record.** Copy
   [../templates/task-execution-record.md](../templates/task-execution-record.md) to
   `planning/records/`, name it after the task (`BRC-075.md`; `BRC-075-076.md` when tasks 075 and
   076 are closed together), and fill it in from what you ran.
   [records/README.md](records/README.md) explains each part of a record.
3. **Decide the status from the record.** Every criterion has passing evidence: `verified`.
   Something built, a criterion still open: `implemented`. Anything else: leave it `planned`.
4. **Edit `tasks.json`.** Set the status of each action and of the task, and add the record's path
   to the task's `evidence` list:

   ```json
   "status": "verified",
   "evidence": [
     "planning/records/BRC-075.md"
   ]
   ```

   If this is the first task of its milestone to start, set the milestone's `status` to
   `in_progress`. If it is the last one to be verified, write a closeout record for the milestone,
   then set the milestone's `status` to `verified`, add `closed_on` and put the closeout record in
   the milestone's `evidence`.
5. **Regenerate the views.**

   ```bash
   python3 -I eng/gen-planning-views.py
   ```

6. **Check.**

   ```bash
   python3 -I eng/gen-planning-views.py --check
   bash eng/check-docs.sh
   ```

   Both must exit 0. `make check-kit` runs both.
7. **Update the documents that describe the feature.** A document that says "Planned, not built"
   with this task's identifier is now wrong. [../docs/roadmap.md](../docs/roadmap.md) is the first
   place to look.

When a task becomes `implemented`, also add one entry for it to `OPEN_ITEMS` in the generator (see
[What the generator adds](#what-the-generator-adds-that-tasksjson-does-not-hold)). The entry says
what verification still needs, and the views show it next to the task.

## The generator

`eng/gen-planning-views.py` reads `tasks.json` and writes the three views. It uses the Python 3
standard library only. Run it from the repository root, with `-I` so that no environment variable
or user package directory changes what Python loads.

| Command | What it does | Exit status |
|---|---|---|
| `python3 -I eng/gen-planning-views.py` | Checks the backlog, then writes the three views. A view that is already correct is left untouched. | 0 written or unchanged; 2 the backlog failed a check |
| `python3 -I eng/gen-planning-views.py --check` | Checks the backlog, then compares what it would write with the files on disk. Writes nothing. | 0 all three match; 1 a view differs or is missing; 2 the backlog failed a check |

This is a real run. In `tasks.json`, BRC-075 and its actions were set to `verified` and its
`evidence` was set to `planning/records/BRC-075.md`, before that record was written. The first
command reports the missing record and the stale views. The second writes the views. After the
record is added, the third confirms that everything agrees:

```console
$ python3 -I eng/gen-planning-views.py --check
warning: planning/tasks.json names evidence file planning/records/BRC-075.md, which does not exist
stale: planning/EXECUTION_ORDER.md
stale: planning/TRACEABILITY.md
stale: planning/VALIDATION.md
planning views: 3 of 3 differ from planning/tasks.json; run: python3 -I eng/gen-planning-views.py
$ python3 -I eng/gen-planning-views.py
warning: planning/tasks.json names evidence file planning/records/BRC-075.md, which does not exist
wrote: planning/EXECUTION_ORDER.md (190 lines)
wrote: planning/TRACEABILITY.md (215 lines)
wrote: planning/VALIDATION.md (1916 lines)
$ python3 -I eng/gen-planning-views.py --check
planning views: 3 files match planning/tasks.json (revision 3)
```

The warning is the generator telling you that step 2 of the procedure above was skipped. It does
not change the exit status, because the generator cannot know whether the record is about to be
added.

The output of the generator contains no timestamp and does not depend on the machine. The same
`tasks.json` and the same script always give the same three files, byte for byte.

### What each view holds

| View | Question it answers | Contents |
|---|---|---|
| [EXECUTION_ORDER.md](EXECUTION_ORDER.md) | What comes when, and what can start now? | Milestone progress; the tasks that can start; every wave in order with task, title, status, dependencies and what each task waits for. |
| [TRACEABILITY.md](TRACEABILITY.md) | Which tasks deliver a requirement, and what backs a milestone? | Requirement to tasks, split by status; milestone to exit criteria, status and evidence; an index of all tasks; notes on what the evidence of a task shows and does not show. |
| [VALIDATION.md](VALIDATION.md) | Is a status backed by evidence? | Counts; the structural checks; closing evidence of milestones; recorded check runs; for every task its acceptance criteria, actions and evidence record. |

Each view starts with a hand-written introduction. That text is kept as constants inside the
script, so the whole file, introduction included, is reproduced by one command. To change the
wording of a view, change the constant and run the generator.

### The checks the generator makes

Before it writes, the generator tests the backlog. One failed check stops it: it prints every
problem, writes no file and exits 2. The rules:

1. `schema_version` is `brainiac-backlog/v2`.
2. Requirement, milestone, task, action and wave identifiers are unique.
3. Every milestone, requirement and dependency that a task names exists. No task depends on
   itself. An action identifier is the task's identifier plus `-Ann`.
4. Every requirement has at least one task.
5. Every task has a requirement, a deliverable, an action and at least two acceptance criteria.
6. Statuses agree: a `verified` task has only `verified` actions, a `planned` task has only
   `planned` actions, an `implemented` task has no `planned` action.
7. A task that is `implemented` or `verified` names an evidence record under `planning/records/`
   and has only `verified` dependencies. A `planned` task names no record.
8. The dependency graph has no cycle.
9. Every task is in exactly one wave of its own milestone, and each dependency is in an earlier
   wave.
10. A `verified` milestone has only `verified` tasks, a `closed_on` date and an evidence record. A
    milestone without a status has only `planned` tasks.
11. The script's own constants name only tasks, milestones and requirements that exist.

This is what a refusal looks like. Here BRC-035 was set to `verified` in `tasks.json` and nothing
else was changed:

```console
$ python3 -I eng/gen-planning-views.py
backlog check failed (planning/tasks.json): no file was written
   x   BRC-035: is verified but has an action that is not
   x   BRC-035: is verified but names no evidence record
   x   BRC-035: is verified but its dependency BRC-030 is not verified
   x   BRC-035: is verified but its dependency BRC-031 is not verified
$ echo $?
2
```

The generator does not open the evidence records. It checks that a record is named, not that the
record proves the criteria. That judgement belongs to the person who closes the task and to the
reviewer who reads [VALIDATION.md](VALIDATION.md).

### What the generator adds that tasks.json does not hold

A few facts were recorded when tasks were closed and have no field in the backlog. They are kept
as data in the script, keyed by task or milestone identifier, and the views show them next to the
task they belong to.

| Constant in the script | Keyed by | What it holds | Where it appears |
|---|---|---|---|
| `OPEN_ITEMS` | Task | What an `implemented` task still needs before it can be `verified`. | EXECUTION_ORDER.md ("What can start now"), VALIDATION.md ("Still needed") |
| `SCOPE_NOTES` | Task | The requirements the evidence addresses, what it shows, and what it does not show. | TRACEABILITY.md |
| `RECORDED_RUNS` | Tasks and milestones | Full check runs noted when waves were closed: the command, the summary result, the limits. | VALIDATION.md ("Recorded runs") |
| `SIDE_MILESTONE_GATE` | Milestone | For a milestone outside the M0 to M7 sequence, the milestone that must be closed first: `K1` needs `M1`. | The "Waits for" column of EXECUTION_ORDER.md |

Keep these in step with the backlog. The generator helps: an `OPEN_ITEMS` entry for a task that
is `verified` is an error, and so is any entry that names an unknown task.

## What can go wrong

| What you see | Cause | What to do |
|---|---|---|
| `stale: planning/<VIEW>.md`, exit 1 | `tasks.json` or the script changed after the views were written, or someone edited a view by hand | Run `python3 -I eng/gen-planning-views.py`. A hand edit is lost: put the change in `tasks.json` or in the script's constants |
| `backlog check failed (planning/tasks.json): no file was written`, exit 2 | `tasks.json` breaks one of the rules above | Read each line that starts with `x`; it names the rule and the identifier. Fix `tasks.json` |
| `x   BRC-077: is in wave K1-W03, not after its dependency BRC-076 in wave K1-W02` | A wave was moved before a wave it depends on | Restore the order of `execution_waves` |
| `x   dependency cycle: BRC-076 -> BRC-077 -> BRC-076` | Two tasks depend on each other | Remove one of the `depends_on` entries |
| `x   eng/gen-planning-views.py: OPEN_ITEMS has an entry for BRC-030, which is verified; delete the entry` | The task was closed and the script still says what it lacks | Delete that entry from `OPEN_ITEMS` in the script |
| `x   planning/tasks.json is not valid JSON: ...` | A comma or quote is missing after an edit | Fix the line and column the message gives |
| `x   schema_version is 'brainiac-backlog/v1'; this generator reads 'brainiac-backlog/v2' only` | The file is not a version 2 backlog | Use the `tasks.json` of this repository |
| `warning: planning/tasks.json names evidence file planning/records/BRC-076.md, which does not exist` | A task points at a record that is not on disk. This is a warning; the exit status is not affected | Write the record, or correct the path |
| `usage: python3 -I eng/gen-planning-views.py [--check]`, exit 2 | An argument other than `--check` was given | Use one of the two forms |
| A task is `verified` and the behaviour you expect is missing | The behaviour is outside the task's acceptance criteria | Read the criteria in VALIDATION.md and the limits in the task's record; do not infer more than they say |

## What is not built

- The views do not show the `deliverables` and `priority` fields. Read them from `tasks.json`
  with the `jq` command shown under [tasks](#tasks).
- Nothing checks that an evidence record covers every acceptance criterion of its task. The
  generator checks the structure of the backlog; a person checks the content of a record.
- The engine does not read `tasks.json`. The backlog plans the development of Brainiac itself; it
  is not an input of the `brainiac` program.

**Read next:** [EXECUTION_ORDER.md](EXECUTION_ORDER.md) to pick a task,
[records/README.md](records/README.md) to read or write an evidence record, and
[../docs/roadmap.md](../docs/roadmap.md) for what the milestones mean for the product.
