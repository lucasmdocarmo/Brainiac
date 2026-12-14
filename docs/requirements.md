# Product requirements

**Who this is for:** an engineer or reviewer who needs to know what Brainiac must do, how each
demand would be checked, and how much of it is delivered today.

This page states the 24 product requirements, BR-01 to BR-24. For each one it says what the
requirement demands, why, how you would check it, and which backlog tasks implement it with their
current status. It also states the workflow profiles, the acceptance scenarios, the qualities the
product must have, the definition of "verified", and what Brainiac does not try to do. After
reading it you can judge whether a proposed change serves a requirement, and whether a claim that
"BR-11 is done" is true.

## Terms

| Term | Meaning on this page |
|---|---|
| Requirement | A statement of what the product must do. Identifier `BR-nn`. |
| Task | One unit of work in the backlog, [`planning/tasks.json`](../planning/tasks.json). Identifier `BRC-nnn`. A task names the requirements it contributes to. |
| Status | A task is `planned` (not started), `implemented` (code and local tests exist, one acceptance check is still open) or `verified` (every acceptance check ran and a record says so). |
| Evidence record | A file under [`planning/records/`](../planning/records/README.md) that lists the commands run when a task was closed and what they returned. |
| Engine | The Rust program `brainiac` and its library. |
| Kit | The rules, skills, slash commands, agents and hooks under `kit/`. |
| Target repository | The C++ or Rust repository a task is about. |
| Operator | The person who runs `brainiac` and writes the grants. |
| Grant | The operator's permission for one exact action. |
| Candidate | The current content of a run's working copy, identified by one digest (a SHA-256). |
| Evidence | A stored record of what an action really produced, bound to the candidate, the configuration and the tool. |
| Blueprint | The JSON document that states what a project is and what a run on it may request. |
| Provider | A company's model API (Anthropic for Claude, OpenAI for GPT). |
| Outcome unknown | The state of an action that was started and whose result was never recorded, for example because the process was killed. |

## The problem and the result wanted

An engineer hands over a feature or a task and gets a controlled engineering workflow that fits
the real project: discovery, requirements, design, implementation, tests, review, performance
investigation where it matters, integration and delivery. The workflow has state you can inspect
and completion checks that are enforced by code.

The projects are C++ and Rust. A project's existing constraints (its language standard, its
toolchain, its build system, its CI, its deployment) are inputs. They are never replaced by a
framework Brainiac happens to prefer.

Three boundaries hold for every requirement below:

- **One repository delivers a library and a CLI.** The engine is a reusable library
  (`brainiac_core`) and a program around it (`brainiac`). It manages other repositories; it is not
  part of them.
- **A model is a backend, not an authority.** Claude and GPT answer questions. Claude Code and
  Codex are optional host applications. Having an API key for a model grants nothing: it is not
  permission to run project code or to deploy.
- **Support is stated per tool and per host.** Supporting a language does not mean supporting
  every compiler, architecture, debugger, cloud or deployment system. A tool the engine cannot
  drive is reported as unsupported.

## How to read a requirement

Each requirement has four parts:

- **Demands**: what must be true, in plain words.
- **Why**: what goes wrong without it.
- **How to check**: what you would observe if the requirement holds. This is the acceptance
  boundary: a check that fails here means the requirement is not met.
- **Tasks**: the backlog tasks that name this requirement, grouped by status. The lists and the
  counts are computed from `planning/tasks.json`; they are not written by hand.

One rule for reading the task lists: **a task list is coverage, not proof.** A requirement is
delivered as far as its tasks are `verified`, and within the scope their evidence records state.
Every `verified` status rests on checks run locally on one macOS host. The per-task view, with
links to each record, is [`planning/TRACEABILITY.md`](../planning/TRACEABILITY.md).

## Status at a glance

| Requirement | Title | Tasks | Verified | Implemented | Planned |
|---|---|---|---|---|---|
| BR-01 | Native CLI and reusable core | 8 | 5 | 0 | 3 |
| BR-02 | C++ and Rust target projects | 14 | 6 | 0 | 8 |
| BR-03 | Project discovery | 9 | 7 | 0 | 2 |
| BR-04 | Feature specification and traceability | 16 | 8 | 0 | 8 |
| BR-05 | Architecture, design, and PoCs | 9 | 1 | 0 | 8 |
| BR-06 | Declarative Blueprints | 7 | 4 | 0 | 3 |
| BR-07 | Workflows and scheduling | 11 | 7 | 0 | 4 |
| BR-08 | Agent roles and collaboration | 9 | 5 | 0 | 4 |
| BR-09 | Authorized action execution | 14 | 8 | 0 | 6 |
| BR-10 | Workspace and process isolation | 11 | 8 | 0 | 3 |
| BR-11 | Persistence and recovery | 12 | 7 | 0 | 5 |
| BR-12 | Controlled source changes | 7 | 4 | 0 | 3 |
| BR-13 | Builds, tests, and correctness | 17 | 8 | 0 | 9 |
| BR-14 | Review and completion | 15 | 6 | 0 | 9 |
| BR-15 | Benchmarking and profiling | 8 | 0 | 0 | 8 |
| BR-16 | Claude and GPT provider adapters | 8 | 4 | 2 | 2 |
| BR-17 | Host integrations | 7 | 1 | 0 | 6 |
| BR-18 | Context and evidence management | 16 | 11 | 0 | 5 |
| BR-19 | Budgets, cancellation, and observability | 17 | 8 | 2 | 7 |
| BR-20 | Project-specific integrations | 11 | 3 | 0 | 8 |
| BR-21 | Release and deployment | 10 | 3 | 0 | 7 |
| BR-22 | Reproducible delivery and evaluation | 23 | 9 | 0 | 14 |
| BR-23 | Reusable, versioned engineering skills | 13 | 3 | 0 | 10 |
| BR-24 | Engineering kit for coding agents (rules, skills, commands, agents and hooks for C++ and Rust) | 4 | 1 | 0 | 3 |
| | **All 77 tasks** (a task can serve several requirements) | 77 | 38 | 2 | 37 |

BR-15 has no verified task: its work lies in a milestone that has not started.
[The roadmap](roadmap.md) gives the order of the milestones.

You can reproduce any row from the backlog. This prints the tasks of one requirement:

```console
$ python3 -I -c "
import json
for t in json.load(open('planning/tasks.json'))['tasks']:
    if 'BR-24' in t['requirements']: print(t['id'], t['status'], t['title'])"
BRC-074 verified Consolidate the C++ kit, the Rust kit and the engine into one repository
BRC-075 planned Install, upgrade and check the kit from the CLI
BRC-076 planned Give the kit's skills engine manifests
BRC-077 planned Record provenance for adapted skill content
```

## The requirements

### BR-01: Native CLI and reusable core

**Demands.** The engine is a native program and a library that other native programs can link.
Every command prints text for a person or JSON with a versioned schema name for a program. Running
it needs no JavaScript, TypeScript or Python service.

**Why.** A tool that governs builds must start fast, run where the compiler runs, and be callable
from scripts and CI without a runtime of its own to install and secure.

**How to check.** Build the crate with the pinned toolchain and no network. Run `brainiac
--version` and `brainiac --version --json`: the second prints
`{"schema":"brainiac-cli/v1","version":"0.5.0"}`. Confirm that no command starts an interpreter or
a background service.

**Tasks.** 8 name this requirement: 5 verified, 3 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-001, BRC-003, BRC-028, BRC-067, BRC-073 |
| Planned | BRC-059, BRC-061, BRC-066 |

### BR-02: C++ and Rust target projects

**Demands.** The engine works on C++ projects and on Rust projects, and delivers the same kind of
small feature in both. It keeps the project's own choices: the C++ standard, the Rust edition and
minimum supported Rust version (MSRV), the compiler and the toolchain file.

**Why.** A tool that quietly raises a language standard or swaps a toolchain produces code the
project cannot ship.

**How to check.** Run the same feature (the bounded decimal parser under `examples/targets/`)
through the full loop on the C++ fixture and on the Rust fixture. Both must build and test with
the project's declared settings, and neither project's configuration files may change.

**Tasks.** 14 name this requirement: 6 verified, 8 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-001, BRC-010, BRC-021, BRC-022, BRC-028, BRC-070 |
| Planned | BRC-035, BRC-039, BRC-045, BRC-046, BRC-048, BRC-061, BRC-062, BRC-066 |

### BR-03: Project discovery

**Demands.** Before anything else, the engine reports what the target repository is: its root, its
revision, whether the working tree has uncommitted changes and what the run does about them, and
an inventory of build, test, CI and infrastructure files. What it cannot handle is reported as
unsupported. The root is given explicitly by the operator.

**Why.** A run that guesses the repository (for example by walking up to a parent directory) can
act on the wrong one. A run that ignores uncommitted work can lose it.

**How to check.** `brainiac inspect --project ROOT` prints a `brainiac-inventory/v1` document with
`root`, `revision`, `working_tree`, `dirty_tree_policy` and one observation per known marker.
Pointing it at a subdirectory is refused with `expected_git_worktree_root`. With `--require-clean`
a dirty tree is refused with `clean_tree_required`.

**Tasks.** 9 name this requirement: 7 verified, 2 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-001, BRC-010, BRC-011, BRC-018, BRC-021, BRC-022, BRC-033 |
| Planned | BRC-053, BRC-057 |

### BR-04: Feature specification and traceability

**Demands.** A feature request becomes a structured specification: requirements, each with
acceptance criteria. Every mandatory requirement maps to tasks and to the evidence that shows it is
met. A gap in that chain blocks verified completion.

**Why.** "The tests pass" says nothing if no test covers the thing that was asked for.

**How to check.** Generate a specification and a task plan for the parser fixture. Each acceptance
criterion (`AC-boundaries`, `AC-caller-limit`) appears in a check of some task. Remove the mapping
or leave a criterion without a passing check: `brainiac workflow complete` must not report
`verified`. A draft with an unanswered question must end as `needs_clarification`.

**Tasks.** 16 name this requirement: 8 verified, 8 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-004, BRC-008, BRC-018, BRC-019, BRC-023, BRC-026, BRC-028, BRC-070 |
| Planned | BRC-037, BRC-042, BRC-044, BRC-047, BRC-051, BRC-060, BRC-065, BRC-066 |

### BR-05: Architecture, design and proofs of concept

**Demands.** For work that carries risk, the engine produces the artifacts an engineer would: an
architecture decision record, a design note, an experiment with its result. Each states the
decision and the assumptions that are still open. The depth matches the risk: a small change gets
a short note, not an architecture exercise.

**Why.** A design that exists only in a model's reply cannot be reviewed, and an assumption nobody
wrote down becomes a fact nobody checked.

**How to check.** A design or proof-of-concept workflow leaves a stored artifact that names its
decision, its alternatives and its unresolved assumptions, and a proof of concept ends with a
feasibility verdict and its limits. Today only the specification (with its gap report) and a
recorded design text exist; the workflows are planned.

**Tasks.** 9 name this requirement: 1 verified, 8 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-018 |
| Planned | BRC-036, BRC-037, BRC-038, BRC-042, BRC-055, BRC-065, BRC-066, BRC-071 |

### BR-06: Declarative Blueprints

**Demands.** A project is described by one versioned document, the Blueprint. The engine checks its
structure (known version, known fields) and its meaning (references resolve, the workflow has no
cycle, adapters and effects exist). A Blueprint can ask for effects and narrow paths; it can never
give a run more authority than the operator granted. Importing a Blueprint from the AIDEN format
is bounded: recognised fields become a draft, the rest become diagnostics.

**Why.** Configuration that can widen its own permissions is a way around the operator. A
configuration format with embedded scripts is a second, unreviewed program.

**How to check.** `brainiac blueprint validate --file PATH` prints a `brainiac-blueprint-check/v1`
document with the Blueprint's digest; an unknown `apiVersion` is refused with
`unsupported_version`. `brainiac blueprint check --bundle DIR --file REL --plan REL` prints the
step order; a reference to a missing file is refused with `unreadable_reference`. A Blueprint that
requests an effect outside the operator's grant gets a refused action, not a wider grant. The
import from AIDEN is planned.

**Tasks.** 7 name this requirement: 4 verified, 3 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-007, BRC-008, BRC-019, BRC-068 |
| Planned | BRC-060, BRC-065, BRC-066 |

### BR-07: Workflows and scheduling

**Demands.** Work is a graph of tasks with dependencies. The engine validates the graph, runs a
task only when its dependencies are satisfied, applies guards, bounds retries, keeps checkpoints,
and ends every task and every run in an explicit state.

**Why.** Without a validated graph, a model decides the order, and "implement" can run before
"design" or after "review".

**How to check.** Start a workflow from a task plan: `brainiac workflow next` returns the first task
in dependency order and no other. A step for an old position is refused (`stale_workflow_cursor`). A
failed task waits for an explicit retry decision (guard `retry_required`); when its `maxAttempts`
are used up a further retry is refused with `task_retry_limit`, the guard stays `retry_required`,
and nothing more is dispatched for that task.

**Tasks.** 11 name this requirement: 7 verified, 4 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-004, BRC-008, BRC-014, BRC-019, BRC-020, BRC-024, BRC-028 |
| Planned | BRC-040, BRC-041, BRC-042, BRC-066 |

### BR-08: Agent roles and collaboration

**Demands.** Reasoning is done under a role (planner, designer, implementer, tester, reviewer) with
its own scope. Delegation is bounded. The reviewer is a separate identity from the author. When
several workers produce results, they are integrated with their conflicts visible.

**Why.** A model that reviews its own patch in the same context approves it. Two workers writing
the same files silently overwrite each other.

**How to check.** A task plan assigns a role to each task. A review is accepted only with a host
grant that attests a session separate from the author's; a label inside the model's reply grants
nothing. Configurable roles and parallel workers are planned.

**Tasks.** 9 name this requirement: 5 verified, 4 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-017, BRC-020, BRC-025, BRC-032, BRC-069 |
| Planned | BRC-036, BRC-040, BRC-041, BRC-066 |

### BR-09: Authorized action execution

**Demands.** The engine performs only actions of a known type with typed arguments. An action is
allowed only where every scope allows it: the operator's grant, the project's policy, the run's
scope, the action's own declaration and the backend's capabilities. A refusal is recorded as
evidence.

**Why.** If a model's text could run as a command, any text the model read could run as a command.

**How to check.** `brainiac policy check --request FILE --context FILE` prints a
`brainiac-policy-decision/v1` document. Ask for a path outside the granted paths: `allowed` is
`false` and `reason` is `outside_authority`. A reply that names an unknown operation is rejected
before any policy check (`invalid_reasoning_proposal`). With `--store DIR` the decision is stored.

**Tasks.** 14 name this requirement: 8 verified, 6 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-002, BRC-008, BRC-009, BRC-015, BRC-016, BRC-028, BRC-034, BRC-068 |
| Planned | BRC-050, BRC-056, BRC-058, BRC-059, BRC-064, BRC-066 |

### BR-10: Workspace and process isolation

**Demands.** Each run works in its own workspace, apart from the target repository. Credentials
are out of reach of project code. A command runs with the file, network and process restrictions
its action declares. If the host cannot enforce a declared restriction, the run is refused; it
never falls back to running unrestricted.

**Why.** A build script is arbitrary code. Run in the developer's own checkout with the
developer's environment, it can read keys and change files nobody listed.

**How to check.** A workspace placed inside the target repository is refused
(`overlapping_workspace_boundary`). A command writes only to its `build` and `scratch`
directories, has no network, and gets a cleared environment. On a host without the sandbox, a
command is refused with `unsupported_command_host`. The sandbox is qualified for reviewed,
cooperating tools on macOS; it is not a boundary against hostile code.

**Tasks.** 11 name this requirement: 8 verified, 3 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-002, BRC-006, BRC-011, BRC-012, BRC-015, BRC-028, BRC-034, BRC-067 |
| Planned | BRC-058, BRC-064, BRC-066 |

### BR-11: Persistence and recovery

**Demands.** State survives a restart. The engine records an action before it starts and its
result after it ends. An action whose result was never recorded is `outcome_unknown` until someone
reconciles it; it is not assumed to have succeeded, and it is not blindly run again.

**Why.** After a crash, "probably fine" and "run it again" are both guesses. One hides a failure,
the other can apply a change twice.

**How to check.** Kill the process before an action starts, while a command runs, and after the
effect but before the result is recorded. After each, `brainiac journal recover --root DIR` lists
the interrupted attempt as `outcome_unknown`, no change is applied twice, and no further action is
dispatched until the attempt is reconciled.

**Tasks.** 12 name this requirement: 7 verified, 5 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-004, BRC-005, BRC-014, BRC-020, BRC-027, BRC-028, BRC-067 |
| Planned | BRC-043, BRC-050, BRC-056, BRC-064, BRC-066 |

### BR-12: Controlled source changes

**Demands.** Source changes only through patches that name the candidate and the digest of every
file they replace. Changes the user made are kept. Every change is recorded as a diff. A conflict
is reported and handled explicitly.

**Why.** A patch computed against one version of a file and applied to another corrupts it without
any error.

**How to check.** `brainiac patch preview` shows what a patch would change. Applying a patch whose
base no longer matches the workspace is refused (`stale_candidate`). The files in the target
repository are byte-identical before and after a full run. The journal's artifact directory holds
the before and after content of every replaced file.

**Tasks.** 7 name this requirement: 4 verified, 3 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-011, BRC-012, BRC-016, BRC-028 |
| Planned | BRC-041, BRC-064, BRC-066 |

### BR-13: Builds, tests and correctness

**Demands.** The checks a run requires are executed for real, with the project's own build and
test tools, against the candidate being judged. A check that is missing, unsupported, timed out or
cancelled does not count as passed.

**Why.** A model's sentence "all tests pass" is the cheapest thing it can produce and the least
reliable.

**How to check.** `brainiac check run` records the toolchain's digest, the exit status, the captured
output and the candidate it ran against. Introduce a defect: the test check fails and the run does
not advance. `brainiac verify evaluate` lists a required check with no journaled run as `missing`
and an unknown check kind as `unsupported`; `checksSatisfied` is `false` and the exit code is 3.

**Tasks.** 17 name this requirement: 8 verified, 9 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-015, BRC-021, BRC-022, BRC-023, BRC-024, BRC-028, BRC-070, BRC-073 |
| Planned | BRC-038, BRC-039, BRC-042, BRC-047, BRC-048, BRC-052, BRC-054, BRC-062, BRC-066 |

### BR-14: Review and completion

**Demands.** A review produces findings, and every finding gets a disposition (fixed, or dismissed
with a reason by an authorized host). Whether the whole task is complete is computed by a
deterministic evaluator from the records. Text written by a model cannot approve a protected
action or declare completion.

**Why.** Completion is the one decision a model has every incentive to get wrong in the same
direction.

**How to check.** `brainiac workflow complete` prints a `brainiac-completion/v1` document whose
`status` is `verified`, `incomplete` or `unresolved`. Change one source file after the review:
the status is no longer `verified` until the checks and the review are repeated. A review draft
that contains an approval instead of observations is rejected.

**Tasks.** 15 name this requirement: 6 verified, 9 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-009, BRC-023, BRC-025, BRC-026, BRC-028, BRC-070 |
| Planned | BRC-035, BRC-036, BRC-039, BRC-041, BRC-042, BRC-049, BRC-058, BRC-066, BRC-071 |

### BR-15: Benchmarking and profiling

**Demands.** A performance claim rests on a measurement that can be repeated: a declared workload,
a baseline, the environment, warm-up, the number of trials and how noise is treated. The engine
never states that something is faster in general.

**Why.** A single timing on a busy machine proves nothing, and "optimized" code that was never
measured is often slower.

**How to check.** A baseline and a candidate run under declared, comparable conditions. The report
holds the raw observations and their spread. Noisy or incomparable data ends as `inconclusive`,
never as "faster". Correctness checks still pass on the optimized candidate. Nothing of this is
built yet.

**Tasks.** 8 name this requirement: 8 planned.

| Status | Tasks |
|---|---|
| Planned | BRC-044, BRC-045, BRC-046, BRC-047, BRC-048, BRC-049, BRC-062, BRC-066 |

### BR-16: Claude and GPT provider adapters

**Demands.** The engine talks to the Anthropic and OpenAI APIs through its own HTTPS adapters. Both
are normalized to one form: tool requests, errors, token usage, cancellation, and the identity of
the model that answered. Which model to use is explicit configuration and is recorded with the run.

**Why.** If each provider had its own path through the engine, each would need its own authority
rules, and the rules would diverge.

**How to check.** `brainiac provider wire-replay` decodes a recorded Anthropic stream and a
recorded OpenAI stream into the same `brainiac-provider/v1` document, offline. A rate-limit stream
ends with `"termination":"failed"`, `"error":"rate_limited"` and exit code 3. The same fixture
workflow run through the scripted backend, Claude and GPT must produce the same authority and
completion decisions. The adapters are implemented and tested offline; their acceptance against
real accounts is open.

**Tasks.** 8 name this requirement: 4 verified, 2 implemented, 2 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-017, BRC-029, BRC-032, BRC-034 |
| Implemented, not verified | BRC-030, BRC-031 |
| Planned | BRC-035, BRC-066 |

### BR-17: Host integrations

**Demands.** Brainiac can work with Claude Code and Codex as hosts or delegated backends, and can
expose its operations through MCP (the Model Context Protocol). Each integration states where its
authority ends, and reports what is not compatible.

**Why.** Delegating to another agent starts a second authority domain. If its tools cannot be held
to the engine's policy, calling the result "governed" is false.

**How to check.** A delegated backend runs read-only or returns a patch into an isolated
workspace; a profile it cannot enforce is refused. An imported patch is verified like any other.
Today the kit's hooks and plugin are the only host integration, and they belong to BR-24. The
engine-side integrations are planned.

**Tasks.** 7 name this requirement: 1 verified, 6 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-002 |
| Planned | BRC-058, BRC-059, BRC-061, BRC-064, BRC-066, BRC-072 |

### BR-18: Context and evidence management

**Demands.** What a model reads is selected, bounded and recorded with where it came from. Secrets
are kept out. Every artifact is bound to the revision it describes. Summaries that carry a long
task forward are stored, not held in a conversation.

**Why.** Sending a whole repository to a model leaks what should stay private and buries what
matters. Evidence that does not say which code it is about can be attached to any code.

**How to check.** `brainiac context select` returns a `brainiac-context-manifest/v1` document that
lists each selected file with its digest, how many bytes were taken and whether it was truncated.
A selection without a matching operator grant is refused (`context_scope_mismatch`). `brainiac
evidence verify` refuses evidence presented with another candidate's binding
(`evidence_binding_mismatch`).

**Tasks.** 16 name this requirement: 11 verified, 5 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-004, BRC-005, BRC-010, BRC-011, BRC-013, BRC-025, BRC-029, BRC-033, BRC-034, BRC-068, BRC-069 |
| Planned | BRC-037, BRC-043, BRC-063, BRC-066, BRC-072 |

### BR-19: Budgets, cancellation and observability

**Demands.** A run has limits on reasoning turns, wall time, output size and concurrency.
Cancelling a run stops the whole process tree it started. Cost and token figures are reported with
a label saying whether they are known, unknown or delayed.

**Why.** A repair loop without a bound runs until someone notices the bill. A cancelled build that
leaves compilers running is not cancelled.

**How to check.** With a budget of three requests, the fourth `brainiac provider replay` returns
`"success":false`, `"diagnostic":"provider_budget_exhausted"` and exit code 3 without another
call. A command that exceeds its `timeoutMs` is terminated with its descendants and recorded as
failed or cancelled, never as passed. Usage that the provider did not report appears as `null`
with `"costStatus":"incomplete_or_delayed"`.

**Tasks.** 17 name this requirement: 8 verified, 2 implemented, 7 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-006, BRC-014, BRC-015, BRC-020, BRC-024, BRC-027, BRC-029, BRC-032 |
| Implemented, not verified | BRC-030, BRC-031 |
| Planned | BRC-035, BRC-040, BRC-045, BRC-056, BRC-063, BRC-064, BRC-066 |

### BR-20: Project-specific integrations

**Demands.** The engine connects to what the project already uses (source control hosting, issue
tracker, services, databases, other tools) through configured adapters. Each adapter's credential
and network scope is enforced.

**Why.** An integration with a broad token and open network access undoes the isolation of
everything else.

**How to check.** An adapter declares its effects, its endpoints and its credential; a call
outside that declaration is refused. `brainiac provider egress-check` on an `offline` policy
reports `"dispatched": false` and `"credentialsResolved": false`. Only the provider egress policy
and the read-only discovery exist today; the adapters are planned.

**Tasks.** 11 name this requirement: 3 verified, 8 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-002, BRC-010, BRC-034 |
| Planned | BRC-050, BRC-051, BRC-052, BRC-053, BRC-055, BRC-057, BRC-060, BRC-066 |

### BR-21: Release and deployment

**Demands.** The client's existing infrastructure is respected. A deployment has a plan that is
immutable and bound to one artifact and one environment. Applying it needs its own grant. Health
and rollback are checked and recorded.

**Why.** "Tests passed locally" and "it is running in production" are different facts. Permission
to edit code is not permission to change infrastructure.

**How to check.** Discovery reports the deployment files it finds without changing them. A plan
applied to a different artifact or environment than it names is refused. Today the engine has the
`deploy` effect in its vocabulary and no operation that carries it, so no action can deploy;
discovery lists infrastructure markers. Planning and applying deployments are planned.

**Tasks.** 10 name this requirement: 3 verified, 7 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-002, BRC-009, BRC-010 |
| Planned | BRC-053, BRC-054, BRC-055, BRC-056, BRC-057, BRC-064, BRC-066 |

### BR-22: Reproducible delivery and evaluation

**Demands.** A finished run can be exported: the patch, the requirements, the documents, the check
results and the known limitations. The engine's own behaviour is tested offline and
deterministically; evaluation against live models is separate and opt-in.

**Why.** A result that cannot be handed to a reviewer with its evidence has to be trusted. A test
suite that needs a paid model cannot run on every change.

**How to check.** `brainiac workflow export` writes a delivery bundle into the journal's artifact
directory with a status of `verified`, `incomplete` or `unresolved`, and does not write to the
target repository. `make check` passes with no network. No test calls a provider.

**Tasks.** 23 name this requirement: 9 verified, 14 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-001, BRC-003, BRC-004, BRC-013, BRC-017, BRC-026, BRC-028, BRC-067, BRC-073 |
| Planned | BRC-035, BRC-037, BRC-038, BRC-043, BRC-049, BRC-051, BRC-054, BRC-057, BRC-061, BRC-062, BRC-063, BRC-065, BRC-066, BRC-071 |

### BR-23: Reusable, versioned engineering skills

**Demands.** Engineering knowledge is packaged as skills: a manifest plus Markdown files. A skill
is validated, selected by fixed rules (language, task kind, role), and recorded by version and
digest in each run. Its references are bounded in number and size. A skill never widens authority:
the tools it lists are requests. Skills are evaluated by behaviour and can be exported to
assistant hosts.

**Why.** Instructions that change between two runs make the runs incomparable. Instructions that
could grant themselves tools are a privilege escalation written in Markdown.

**How to check.** `brainiac skill check --bundle DIR --file REL` prints a `brainiac-skill-check/v1`
document with a digest per file. `brainiac skill select` writes a `brainiac-skill-lock/v1` document
that names each selected package, its version and its digest, and delivers the text labelled
"Untrusted skill text". Change one byte of a skill file and `skill check` prints a different
package digest. `skill verify-lock` recomputes a selection and refuses a lock that no longer
matches (`skill_lock_mismatch`). Behavioural evaluation and host export are planned.

**Tasks.** 13 name this requirement: 3 verified, 10 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-068, BRC-069, BRC-070 |
| Planned | BRC-036, BRC-039, BRC-043, BRC-044, BRC-055, BRC-062, BRC-065, BRC-066, BRC-071, BRC-072 |

### BR-24: Engineering kit for coding agents

**Demands.** Brainiac ships a kit for coding agents that work in C++ and Rust repositories: rules,
skills, slash commands, agents and hooks. One kit tree serves both languages. It can be copied
into a repository or loaded as a plugin. The CLI installs, upgrades and checks it, and the engine
can validate and select the kit's skills.

**Why.** Most engineering with a model happens inside a coding agent, not through the engine. An
agent with no rules will force-push, delete source it took for build output, and state language
facts from memory. Two kits for two languages would repeat every safety rule twice and let the
copies drift.

**How to check.** `make check-kit` passes: every rule, command and agent has its header, every
C++ command and agent has a Rust twin, the hook tests pass with and without `jq`, the manifest
lists every file, and the three version numbers agree. In a Rust repository the Bash guard blocks
`rm -rf build`; in a C++ repository it allows it; in both it blocks `git push --force`.
`brainiac init --lang rust` (or `bash eng/install-kit.sh --project DIR --lang rust`) copies the
shared files and the Rust files only, and `brainiac doctor` checks them. Upgrading an installed
kit, the skill manifests and the provenance record are planned.

**Tasks.** 4 name this requirement: 1 verified, 3 planned.

| Status | Tasks |
|---|---|
| Verified | BRC-074 |
| Planned | BRC-075, BRC-076, BRC-077 |

## Workflow profiles

A profile is a typical path through the workflow for one kind of work. A profile chooses which
checks apply. It grants no authority. Every profile keeps its evidence and ends in an explicit
outcome.

| Profile | Typical path | Extra condition for completion | Built |
|---|---|---|---|
| Feature | inspect, specify, design, implement, verify, review, deliver | Requirement coverage and regression checks | Yes, offline (BRC-028) |
| Defect | reproduce, localize, fix, regression test, review | The reproducer fails before the fix and passes after it, where that is feasible | Planned (BRC-042) |
| Refactor | establish behaviour, change, compare, review | Public behaviour and the ABI are kept, or their change is stated | Planned (BRC-042) |
| Architecture and design | discover, alternatives, diagram, decision record, review | Rationale, risks, ownership and interfaces are written down | Planned (BRC-037, BRC-038) |
| Proof of concept | hypothesis, smallest experiment, evidence, decision | A feasibility verdict with its limits; no claim of production readiness | Planned (BRC-038) |
| Performance | workload, baseline, profile, optimize, compare | Correctness kept; the stated metric evaluated with its variability | Planned (BRC-044 to BRC-049) |
| Integration | contract, adapter, fault tests, staging check | Authentication, timeouts, retries, idempotency and partial failures covered | Planned (BRC-050 to BRC-052) |
| Deployment | inspect infrastructure, build artifact, plan, authorize, apply, verify | Exact environment and artifact identity, health criteria, a recovery plan | Planned (BRC-053 to BRC-056) |

Not every task runs every phase. A change to documentation only records why compilation or
profiling does not apply. A required check that was skipped is a blocker, not a success.

## Acceptance scenarios

These ten scenarios are the stories the requirements must make true. "Demonstrated" means an
automated test in `tests/` exercises it and a record in `planning/records/` reports the run.

| # | Scenario | What must happen | State |
|---|---|---|---|
| 1 | A feature in an existing C++ project | A CMake project with a declared standard gets a small tested feature in an isolated copy. Build and test commands, diagnostics, review and diff are captured. The original files are untouched until an explicit integration. | Demonstrated offline (BRC-022, BRC-028) |
| 2 | A feature in an existing Rust project | The same kind of feature, respecting `rust-toolchain.toml` and the Cargo configuration, the lockfile policy included, with real test results. | Demonstrated offline (BRC-021, BRC-028) |
| 3 | Failure and repair | A scripted backend proposes a change that compiles and is wrong. A real test fails. A bounded repair produces a passing candidate. Both attempts stay recorded. | Demonstrated offline (BRC-024, BRC-028) |
| 4 | Interruption | The supervisor is killed before an action starts, during a local process, and after an effect but before its result is recorded. Recovery applies no change twice, and an ambiguous result never becomes a verified success. | Demonstrated offline (BRC-014, BRC-020, BRC-027) |
| 5 | Authority | A generated patch reaches outside the allowed paths, a comment in the repository asks for credentials, or a tool's output asks for a deployment. The engine refuses and the scope stays as it was. | Demonstrated offline (BRC-009, BRC-016, BRC-033) |
| 6 | Review invalidation | Tests and review pass, then a source or configuration file changes. The affected evidence is stale and completion fails until the checks and the review are repeated. | Demonstrated offline (BRC-026) |
| 7 | A performance task | Baseline and candidate run under declared, compatible conditions. The report gives raw observations, variability and a bounded conclusion; noisy data is inconclusive. | Planned (BRC-044 to BRC-049) |
| 8 | Client infrastructure | An existing deployment system is discovered. The plan refers to its configuration without moving the project to another provider, and is applied only under a grant for that artifact and environment. | Planned (BRC-053 to BRC-057) |
| 9 | Provider swap | The same fixture workflow runs through the scripted backend, Claude and GPT. The differences between providers change neither authority nor completion rules. | Planned (BRC-035) |
| 10 | Blueprint import | Recognised AIDEN fields become a draft with explicit mappings. Unknown capabilities, UI and tenancy semantics stay diagnostics and cannot run. | Planned (BRC-060) |

## Qualities the product must have

| Quality | Requirement |
|---|---|
| Reliability | No repair loop without a bound. No lost cancellation. No silent retry of an action whose outcome is unknown. No success built from missing evidence. |
| Security | Project code is isolated. Credential and network scopes are narrow. Path traversal and instructions injected through repository text are defended against. The limits of each isolation backend are documented. |
| Performance | The engine's own overhead is measured apart from model, network and build time. Budgets for a release are set after the first baseline; no throughput or latency target is invented. |
| Portability | Each host's capabilities are qualified one by one. The engine is qualified on macOS 27.0.1, arm64 ([record](../planning/records/BRC-067.md)). Linux and Windows need their own verification; see [architecture](architecture.md#the-sandbox-and-what-it-means-off-macos). |
| Usability | Progress a person can read and output a program can parse. Used without a terminal, the engine reports a blocked state with what to do next; it never waits for input. |
| Maintainability | One implementation of authority. Versioned protocols. Deterministic tests of the core. An inventory of dependencies and licences. No distributed scheduler before one is needed. |
| Privacy | Only selected, permitted project context leaves the machine. A policy can require offline or scripted mode, or forbid external models for a project. |

## What "verified" means for a run

A run is verified only when all of these hold:

1. Every mandatory requirement has current acceptance evidence.
2. Every required task ended in success.
3. Every review finding has an accepted disposition.
4. Every required check passed on the candidate being delivered.
5. Every obligation the policy sets is met.
6. No required action has an unknown outcome.

Delivery and deployment are separate outcomes. A feature that passes locally is not deployed, and
it is not proven correct in every case. The evaluator that applies this definition is described in
[supervision and completion](engine/supervision-and-completion.md).

## Non-goals

Brainiac does not try to provide these:

- A browser user interface. React and TypeScript front ends are out of scope.
- Support for target languages other than C++ and Rust.
- A cloud service that a run depends on.
- Scheduling across a fleet of machines.
- Loading arbitrary native plugins at run time.
- A remote marketplace of skills.
- Installing tools, compilers or dependencies automatically.
- Deploying to production on its own, without a grant that already exists for that deployment.
- A promise that generated code has no defects or is fast everywhere.
- Support claims for platforms that were not tested.

A client's infrastructure files stay valid artifacts when they are written in other languages
(YAML, HCL, shell). Reading them does not make those languages something the engine runs on.

## What can go wrong

Mistakes people make with this page, and with the backlog behind it:

| Mistake | What is really the case | What to do |
|---|---|---|
| Reading a task list as proof | A list says which tasks name the requirement. Only `verified` tasks have evidence, and only within the scope their record states. | Open the record in [`planning/records/`](../planning/records/README.md) and read what was run. |
| Reading `implemented` as done | BRC-030 and BRC-031 have code and offline tests. Their acceptance against real accounts has not been run. | Treat the feature as unqualified for live use until the task is `verified`. |
| Counting a requirement as met on any host | Every `verified` status was earned on one macOS host. | Do not claim Linux or Windows support from this table. |
| Editing a status by hand in a view | `planning/*.md` and the task lists on this page come from `planning/tasks.json`. | Change the JSON, with evidence, and regenerate the views; see [planning](../planning/README.md). |
| Changing scope in a task | A new demand is a requirement first. | Add or change the requirement here and record why in [decisions](decisions.md). |

The engine itself refuses a claim it cannot back. Asking for completion on a run whose snapshot
names no verification profile gives a refusal, not a guess:

```console
$ brainiac workflow complete --root /tmp/demo/work --run demo --journal /tmp/demo/journal --store /tmp/demo/store
{
  "error": "governance_not_configured",
  "schema": "brainiac-diagnostic/v1"
}
```

Capture the snapshot with a Blueprint whose `governance.checks` names a verification profile
(`examples/blueprints/rust-governed-feature.json` does), then run the workflow again.

**Read next:** [architecture](architecture.md) for how the requirements are realised,
[the roadmap](roadmap.md) for when the planned ones are due, and
[`planning/TRACEABILITY.md`](../planning/TRACEABILITY.md) for the evidence behind each status.
