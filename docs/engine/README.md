# The engine: where to start and every command

**Who this is for:** anyone about to use or change the `brainiac` command-line program. Start
here to find the document that explains a topic or a command.

The engine runs an engineering task on a C++ or Rust repository under control. This page gives the
shortest useful mental model, a reading order, and a table of every command with the document that
explains it.

## The model in one minute

Four ideas carry the whole engine.

| Idea | What it means | Why |
|---|---|---|
| **Frozen inputs** | Before any work, the engine captures a *snapshot*: a manifest of the project's files and configuration with a digest of each. Everything later refers to the snapshot's id | So a result can be tied to exactly what it was produced from |
| **An isolated workspace** | Work happens in a per-run copy made from the snapshot, held by one owner at a time under a *lease* | So the real repository is never half-changed and two runs never collide |
| **Proposals, not actions** | The reasoning backend (a model, or a script standing in for one) only proposes typed operations. The engine checks each against the operator's *grant* and performs it itself | So no text from a model or a repository can widen what a run may do |
| **A journal and evidence** | The engine records its intent before an effect and the result after it, and stores every output as *evidence* with a digest. An outcome it cannot determine blocks the run until reconciled | So a crash never turns into a silent success, and every claim can be checked |

## Reading order

1. [Architecture](../architecture.md): the modules and how a run flows through them.
2. [Snapshots, workspaces and evidence](snapshots-workspaces-evidence.md): the engine's state.
3. [Authority and policy](authority-and-policy.md): who may do what.
4. [Actions and checks](actions-and-checks.md): how a workspace is changed and the result proven.
5. [Planning](planning.md): from a request to a specification and a task plan.
6. [Supervision and completion](supervision-and-completion.md): the workflow that drives a run.
7. [Skills and agents](skills-and-agents.md): the engine's skill packages.
8. [Providers](providers.md): talking to a model provider.
9. [Engineering standards](engineering-standards.md): the rules the engine's own code follows.

To do it instead of reading about it: [run the offline loop](../guides/run-the-offline-loop.md).
The findings of the latest code review are in [review-2026-12.md](review-2026-12.md).

## How every command behaves

- **Output is JSON on standard output.** Most documents carry a `schema` field such as
  `brainiac-snapshot/v1`; a consumer should check it. The five daily commands are the exception:
  text by default, JSON with `--json`.
- **`--help` prints a short overview and `brainiac help COMMAND` every form of one command.** A
  command given wrong arguments answers `Invalid arguments. Run brainiac --help.` followed by that
  command's forms.
- **`--json` with no command prints the list of commands** as a
  `brainiac-cli/v1` document. That list is the public set of commands.
- **Exit status:** 0 for success, 2 for invalid arguments or input, 3 for a command that ran and
  reports a result that is not a success (a failed check, a workflow that is not ready, a
  verification that is not satisfied), 1 when the output could not be written. The exact rules are
  in [engineering standards](engineering-standards.md).
- **Paths are explicit.** An engine command names its project, store, journal and workspace root.
  The engine never guesses a repository from the current directory. (`init` and `doctor` use the
  current folder unless `--project` names another.)
- **A `… schema` command prints a JSON schema** and needs no input. Use it to validate a file
  before passing it to the command that consumes it.

## Every command

88 entries are in the list `brainiac --json` prints: `--help`, `--version`, five daily commands and
81 engine commands. `brainiac help COMMAND` prints every form of one command with what it does.
They are grouped here by the document that explains them.

### Daily use: [use the kit](../guides/use-the-kit.md)

These five are for a person or an agent at work in a project. They print text (coloured on a
terminal: C++ blue, Rust orange) and a JSON document with `--json`, and they default to the current
folder.

| Command | What it does |
|---|---|
| `help` | Prints the overview, or every form of one command |
| `init` | Puts the kit into a project; detects the language; never replaces a file of yours |
| `skills` | Lists the kit's skills by language |
| `skill show` | Prints one kit skill |
| `doctor` | Checks a project's kit, hooks and tools. Changes nothing |

### State: [snapshots, workspaces and evidence](snapshots-workspaces-evidence.md)

| Command | What it does |
|---|---|
| `inspect` | Reports what a project is: its Git state, languages, build files and existing engineering setup. Changes nothing |
| `blueprint schema` | Prints the schema of a Blueprint, the document that describes a workflow and its inputs |
| `blueprint validate` | Checks a Blueprint's structure and prints its digest |
| `blueprint check` | Checks a Blueprint in its bundle against a plan: the semantic stage |
| `snapshot capture` | Freezes a project and its configuration into a snapshot in a store |
| `snapshot verify` | Checks that a project still matches a snapshot |
| `workspace create` | Creates the isolated per-run workspace from a snapshot |
| `workspace cleanup` | Removes a run's workspace |
| `evidence record` | Stores a payload as evidence with its metadata and digest |
| `evidence verify` | Checks stored evidence against a binding |
| `journal recover` | Reports and reconciles the action journal after a restart |

### Authority: [authority and policy](authority-and-policy.md)

| Command | What it does |
|---|---|
| `policy check` | Evaluates one action request against a context and prints the decision. Diagnostic: it performs nothing |
| `protocol check` | Validates one protocol frame read from standard input |

### Effects: [actions and checks](actions-and-checks.md)

| Command | What it does |
|---|---|
| `patch schema` | Prints the schema of a patch proposal |
| `patch preview` | Shows what a patch would change in a workspace, without changing it |
| `patch apply` | Applies a revision-checked patch to a workspace under a grant, journaled |
| `patch reconcile` | Settles a patch attempt whose outcome is unknown after a crash |
| `command schema` | Prints the schema of a command request |
| `command run` | Runs one supervised command in a workspace under a grant |
| `candidate inspect` | Reports the workspace's current candidate: what differs from the snapshot |
| `toolchain schema` | Prints the schema of a toolchain description |
| `toolchain inspect` | Identifies an executable by absolute path and digest |
| `check schema` | Prints the schema of a check |
| `check options-schema` | Prints the schema of the options a check plan takes |
| `check inspect` | Reports what a check adapter (`cargo` or `cmake-ctest`) finds in a workspace |
| `check plan` | Produces the exact commands a check will run, for a toolchain |
| `check run` | Runs a planned check under a grant and records the result |
| `verify schema` | Prints the schema of a verification profile |
| `verify request-schema` | Prints the schema of a verification request |
| `verify evaluate` | Decides from recorded evidence whether a profile's requirements are satisfied |

### Planning: [planning](planning.md)

| Command | What it does |
|---|---|
| `script schema` | Prints the schema of a reasoning script, the file of prepared answers that stands in for a model |
| `script request-schema` | Prints the schema of a reasoning request |
| `script check` | Validates a script in its bundle |
| `script request-digest` | Prints the digest that binds a request to its scripted answer |
| `script replay` | Replays requests against a script and reports each answer |
| `spec input-schema`, `spec draft-schema`, `spec schema` | Print the schemas of a specification's input, draft and final form |
| `spec prepare` | Binds a request to a run and its snapshot, ready for drafting |
| `spec plan` | Obtains a draft specification from the backend and validates it into the final artifact |
| `plan input-schema`, `plan draft-schema`, `plan schema` | Print the schemas of a task plan's input, draft and final form |
| `plan prepare` | Binds a specification to a run, ready for planning |
| `plan generate` | Obtains a draft task plan from the backend and validates it into the final artifact |
| `context schema` | Prints the schema of a context selection |
| `context select` | Selects, within byte limits and under a grant, the context a request may carry |

### Supervision: [supervision and completion](supervision-and-completion.md)

| Command | What it does |
|---|---|
| `workflow start` | Starts a run from an accepted task plan |
| `workflow status` | Reports the run's state |
| `workflow next` | Reports what the run needs next |
| `workflow step` | Performs one step from a packet, under a grant |
| `workflow diagnose` | Explains why a run is blocked |
| `workflow retry`, `workflow repair`, `workflow cancel` | Apply a recorded decision to a failed or blocked run |
| `workflow review-prepare` | Prepares the material for the independent review |
| `workflow review` | Records a review under a review grant |
| `workflow review-dispose` | Records the dispositions of review findings |
| `workflow review-schema` | Prints the schema of a review draft |
| `workflow disposition-digest` | Prints the digest that binds a set of dispositions |
| `workflow complete` | Checks everything completion requires and marks the run complete |
| `workflow export` | Writes the immutable result of a completed run |

### Skills: [skills and agents](skills-and-agents.md)

| Command | What it does |
|---|---|
| `skill schema` | Prints the schema of a skill package's manifest |
| `skill check` | Validates a skill package in its bundle |
| `skill selection-schema`, `skill request-schema` | Print the schemas of a skill selection and of its request |
| `skill select` | Selects the skills for a task and locks the selection |
| `skill verify-lock` | Checks that a locked selection still matches the skills on disk |

### Providers: [providers](providers.md)

| Command | What it does |
|---|---|
| `provider schema` | Prints the schema of the normalized provider events |
| `provider route-schema`, `provider budget-schema`, `provider egress-schema`, `provider http-schema`, `provider live-schema` | Print the schemas of a route, a budget, an egress policy, HTTP options and a live host configuration |
| `provider normalize` | Turns recorded provider events into the normalized stream for a request and route |
| `provider egress-check` | Validates an egress policy |
| `provider budget-status` | Reports a run's budget from the ledger |
| `provider replay` | Replays recorded events through routing and budgets, offline |
| `provider wire-replay` | Replays recorded wire bytes through an HTTP adapter's parser, offline |
| `provider live` | **Paid.** Sends one request to a live provider on the operator's account |
| `provider smoke` | **Paid.** Runs the live acceptance check for a provider adapter |

`provider live` and `provider smoke` are run by the operator only. Nothing in this repository runs
them, and the kit's billing guard blocks a coding agent from running them.

## Where the inputs for these commands are

`examples/` holds a working input for most commands, grouped by topic, each folder with a README:
see [`examples/README.md`](../../examples/README.md). The schemas are in `schemas/`.

## What can go wrong, in general

| What you see | Meaning | What to do |
|---|---|---|
| `Invalid arguments. Run brainiac --help.` with exit status 2 | The command or an option is not recognised, or an option is missing | Compare with `brainiac --help`; options are named, never positional |
| `{"error": "expected_git_worktree_root"}` | The project path is not the root of a Git worktree | Give the repository's root. The engine never searches upward for one |
| A document with `"error": "…"` | A refusal with a stable code | Look the code up in the document for that command's area; each has a table of its refusals |
| Exit status 3 with a normal-looking document | The command ran and the result is not a success | Read the document: a failed check, a guard that is not `ready`, an unsatisfied verification |
| A sandbox error from `command run` or `check run` | Supervised execution needs macOS Seatbelt | Run on macOS; there is no weaker fallback by design |

**Read next:** [the architecture](../architecture.md), then
[snapshots, workspaces and evidence](snapshots-workspaces-evidence.md).
