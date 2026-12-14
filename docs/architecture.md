# Architecture

**Who this is for:** an engineer who has read the [README](../README.md) and now wants to know how
Brainiac is put together: which part does what, where the code for it is, and where its data lives.

This page covers the whole product. It explains the two parts (the engine and the kit) and how they
relate, walks through the repository, lists every module of the engine with the commands it serves,
follows one run from the first command to the exported result, and says which parts trust which.
After reading it you can find the file that implements a behaviour, predict where a command reads
and writes, and tell what is built from what is planned. Each area has its own deep document; this
page links to them instead of repeating them.

## Terms

| Term | Meaning on this page |
|---|---|
| Engine | The Rust program `brainiac` and its library `brainiac_core`. Code in `src/`. |
| Kit | Rules, skills, slash commands, agents and hooks for a coding agent. Files in `kit/`. |
| Operator | The person who runs `brainiac` and owns the machine. Everything the operator writes (grants, packets, scripts) is trusted. |
| Host | The operator's side of a run: the engine's own code and the operator's files. The opposite of "model" and "target". |
| Target repository | The C++ or Rust repository the task is about. The engine reads it and never writes to it. |
| Digest | The SHA-256 of some bytes, written as 64 lowercase hexadecimal characters. The engine names every stored thing by its digest. |
| Bundle | A directory of configuration the operator selects: the Blueprint, its workflow and plan, the snapshot policy, and optional governance files and skills. |
| Blueprint | A JSON document (`apiVersion: brainiac/v1`, `kind: ProjectBlueprint`) that states what a project is and what a run on it may request. |
| Snapshot | A frozen copy of the selected files of the target repository together with the bundle, stored as one archive named by its digest. |
| Store | A directory of immutable files, each named by the digest of its content. Also called the artifact store. |
| Workspace | A per-run directory with three areas: `source` (a copy of the snapshot), `build` and `scratch`. All changes happen here. |
| Lease | The exclusive lock on one workspace. One process holds it at a time. |
| Candidate | The current content of a workspace's `source` area, identified by one digest. Every patch produces a new candidate. |
| Reasoning backend | Whatever answers a reasoning request: today the scripted backend, which replays prepared answers. |
| Proposal | What a reasoning backend returns: a typed request for one action, a draft, or a refusal. A proposal does nothing by itself. |
| Action | One typed operation the engine can perform: inspect, record a design, apply a patch, run a command, run a check. |
| Grant | A file written by the operator that allows one exact action, named by the action's digest. |
| Policy | The pure function that decides whether an action is inside the grant. |
| Journal | A SQLite database that records every attempt before and after it runs, plus the workflow's state. |
| Attempt | One execution of one action, with a state such as `prepared`, `running`, `succeeded` or `outcome_unknown`. |
| Evidence | A stored record of what an action really produced, bound to the candidate, the configuration and the tool it used. |
| Check | A build or test run through the project's own tool (Cargo, or CMake with CTest). |
| Packet | The operator's input to one workflow step: the action, the work to do, and the workflow position it applies to. |
| Provider | A company's model API (Anthropic, OpenAI). A provider is one kind of reasoning backend. |

## Two parts, one product

Brainiac attacks one problem from two sides: an AI model that writes code will, sooner or later,
do something nobody asked for, or say that something works when it does not.

**The kit works from inside the agent.** It is installed in a repository and shapes how a coding
agent (Claude Code first; Codex, Copilot and Cursor read parts of it) behaves there: rules the
agent reads, hooks that stop dangerous commands, skills that hold verified C++ and Rust knowledge,
and slash commands and agents that turn a task into a fixed procedure. The agent still decides
what to do; the kit narrows what it can get wrong. See [the kit overview](kit/overview.md).

**The engine works from outside the model.** The model never touches the repository. It is asked a
question and returns a proposal. Deterministic code then decides whether the proposal is allowed,
performs it in an isolated workspace, runs the project's real build and tests, records what
happened, and decides from the records, not from the model's words, whether the task is done. See
[the engine documents](engine/README.md).

### How the two parts relate today

| Connection | Where it is enforced |
|---|---|
| One repository and one gate: `make check` runs the engine's checks and the kit's checks. | `Makefile` |
| One version, 0.5.0, in `Cargo.toml`, `kit/.claude/.claude-plugin/plugin.json` and `kit/manifest.json`. | `eng/check-kit.sh` fails when they differ |
| One rule about paid model usage: an agent never starts it. The kit's billing guard blocks the engine's two commands that call a provider (`provider live` and `provider smoke`). | `kit/.claude/hooks/claude-billing-guard.sh`, tested by `eng/test-hooks.sh` |
| One list of kit files with their owner (`core`, `cpp`, `rust`), which the shell installer reads to copy one language or both. | `kit/manifest.json`, `eng/install-kit.sh` |

Apart from these, the two parts do not call each other. The engine does not read the kit, and the
kit's hooks do not run the engine. The engine has its own small skill packages (five, under
`examples/skills/native/`) that are separate from the kit's 35 skills.

### What is planned to connect them

| Planned, not built | Backlog task |
|---|---|
| `brainiac kit list`, `init`, `adopt`, `upgrade` and `doctor`: install and maintain the kit from the CLI, with a lock file that records the hash of every installed file. | BRC-075 |
| A `brainiac-skill/v1` manifest for each kit skill, so `brainiac skill check` validates the kit's skills and `brainiac skill select` can choose them. | BRC-076 |
| A provenance value for skill content adapted from another project, with its licence and source. | BRC-077 |

The decision behind this shape is
[ADR-027](decisions.md#adr-027-one-repository-and-one-kit-for-c-and-rust).

## The repository

```text
Cargo.toml  Cargo.lock      the engine's crate; the version here is the product's version
rust-toolchain.toml         pins Rust 1.96.0 with rustfmt and clippy
Makefile                    the gate: check = check-engine + check-kit
README.md  AGENTS.md  CLAUDE.md  CHANGELOG.md  THIRD-PARTY-NOTICES.md
src/                        the engine: library brainiac_core, binary in main.rs
  main.rs  lib.rs           entry point, help text, exit codes
  local_commands.rs         argument checking and dispatch for most commands
  protocol/                 the typed message frames and record types
  provider/                 budgets, credentials and egress, the HTTPS connectors
  supervisor/               completion, repair, review, cancellation
  feature_spec/  task_plan/  skills/     the planners and the skill selector
  *.rs                      one file per mechanism; see "The engine's modules"
schemas/                    JSON schemas the engine prints with its `... schema` commands
tests/                      integration tests, one file per milestone area, and fixtures
examples/                   input files for the commands; used by the tests and by the documents
  targets/cpp  targets/rust   two small projects with the same parser feature
  host_probe/  storage_probe.rs   two Cargo examples: the process probe and the storage crash probe
templates/                  blank forms: decision record, task record, review report and others
planning/
  tasks.json                the backlog: requirements, milestones, tasks; the source of truth
  *.md                      views generated from tasks.json
  records/                  evidence written when a task was closed; never rewritten
kit/
  manifest.json             every kit file with its owner (core, cpp, rust) and kind; generated
  .claude/                  the kit as it lands in a repository's .claude/; also the plugin root
    .claude-plugin/plugin.json   the plugin manifest, name "brainiac"
    settings.json           hook wiring and the "ask before git" permission, for a copied install
    brainiac/               BRAINIAC.md (shared rules), cpp.md and rust.md (per language)
    rules/                  4 shared rule files; rules/cpp/ has 7, rules/rust/ has 6
    hooks/                  7 hook scripts, hooks.json (plugin wiring), lib/ (helpers), README.md
    skills/                 35 skills, one folder each (23 C++, 12 Rust)
    commands/  agents/      22 slash commands and 18 agents, half per language (cpp-*, rust-*)
    knowledge/decisions/    the kit's own decision records
    fixes/                  the index and template for recorded fixes
  templates/                AGENTS.md and CLAUDE.md templates for a repository that uses the kit
  repo/                     pointer files for Copilot (.github/) and Cursor (.cursor/)
.claude-plugin/marketplace.json   lets Claude Code install the kit as a plugin from this repository
eng/                        maintenance scripts: checks, hook tests, installer, generators
docs/                       this documentation; docs/reviews/ holds dated review records
.github/workflows/check.yml CI: the whole gate on macOS, the kit half on Linux
```

Two things about this layout are deliberate:

- **The engine stays one crate at the repository root.** Its verification records name paths such
  as `src/journal.rs`; a Cargo workspace would change every one of them and add nothing today.
- **`kit/.claude` has two uses.** The same tree is what the installer copies into a repository's
  `.claude/` and what Claude Code loads as a plugin. There is one copy of every rule, hook and
  skill, so the two ways of loading the kit cannot drift apart.

## The engine

### The idea behind every module

A model's output is text. Text can be wrong, and it can be shaped by whatever the model read: a
comment in the repository, a line in a build log. If that text could run a command, a comment in a
source file could run a command.

So the engine separates **proposing** from **acting**. A reasoning backend returns a proposal, and
that is all it can do. Four things must then be true before anything happens:

1. The proposal decodes into a known, typed action. Unknown operations and extra fields are
   rejected.
2. The operator has written a grant for that exact action, and the policy function finds the action
   inside the host, project, run and backend scopes.
3. The journal has recorded that the action is about to run.
4. The action still refers to the current candidate and configuration.

After the action, the journal records the result and the evidence. Completion is computed from
those records. The model's statement that the work is finished is never an input.

### Layers

```text
  operator (terminal)
      |
      v
+--------------------------------------------------------------------------------+
| CLI            main.rs, lib.rs, local_commands.rs                              |
|                parse arguments, print JSON, choose the exit code               |
+--------------------------------------------------------------------------------+
| Supervision    supervisor.rs + completion, repair, review, lifecycle           |
|                one workspace owner; picks the next task; derives completion    |
+---------------------------------------+----------------------------------------+
| Reasoning (proposes)                  | Actions (acts)                         |
|  reasoning.rs       scripted backend  |  policy.rs      admission decision     |
|  feature_spec/      specification     |  patch.rs       file replacements      |
|  task_plan/         task graph        |  executor.rs    sandboxed commands     |
|  skills/, context.rs   what the       |  checks.rs, toolchain.rs  build, test  |
|                     model may read    |  verification.rs  required checks      |
|  review.rs          review drafts     |                                        |
|  provider/          model providers   |                                        |
+---------------------------------------+----------------------------------------+
| State          journal.rs, artifact_store.rs, evidence.rs, workspace.rs,       |
|                candidate.rs, ownership.rs                                      |
+--------------------------------------------------------------------------------+
| Inputs         discovery.rs, snapshot.rs, governance.rs, bounded_fs.rs         |
+--------------------------------------------------------------------------------+
| Contracts      protocol/, authority.rs, blueprint.rs, semantic.rs              |
|                types and validation only; no file writes, no processes         |
+--------------------------------------------------------------------------------+
```

A layer uses the layers below it. The reasoning column never calls the actions column: a proposal
travels up to the supervisor (or to the operator at the terminal) and comes back down as a packet
with a grant.

### The engine's modules

Each row is one source file under `src/`. "Commands" lists the `brainiac` commands whose behaviour
lives in that file; "none" means the file is used by other modules only. The full command reference
is in [the engine index](engine/README.md).

**Entry and contracts**

| Module | Responsibility | Commands |
|---|---|---|
| `main.rs` | Reads the arguments, calls the library, writes one JSON document, and maps the result to an exit code. | all (exit codes) |
| `lib.rs` | Help text, version, and the machine-readable command list. | `--help`, `--version`, `--json` |
| `local_commands.rs` | Checks that a command has exactly its expected arguments, keeps operator files outside the target and the workspace, and calls the module that does the work. | all commands except the seven that `main.rs` handles itself (`protocol check`, `blueprint schema`, `blueprint validate`, `blueprint check`, `inspect`, `snapshot capture`, `snapshot verify`) |
| `protocol/mod.rs`, `protocol/records.rs` | The versioned message frame (`brainiac-protocol/v1`) and the record types: identifiers with a checked prefix (`run:`, `task:`, `action:`), digests, action proposals, operations. | `protocol check` |
| `authority.rs` | The fixed list of effects an action can have (`read_source`, `patch_source`, `execute_process`, `export_evidence`, `network`, `use_credential`, `write_remote`, `delegate`, `deploy`). | none |
| `blueprint.rs` | Decodes a Blueprint and rejects unknown versions and fields. Computes its digest. | `blueprint schema`, `blueprint validate` |
| `semantic.rs` | Checks a Blueprint, its workflow and its plan against the built-in action contracts: references, cycles, adapters, effects. | `blueprint check` |
| `policy.rs` | The admission decision: is this resolved action inside every scope, not stale, and approved if approval is required? Pure; reads no file. | `policy check` |

**Inputs**

| Module | Responsibility | Commands |
|---|---|---|
| `discovery.rs` | Read-only inventory of a target repository: Git root and revision, clean or dirty tree, build, test, CI and infrastructure markers. | `inspect` |
| `snapshot.rs` | Copies the selected source files and the bundle into one archive in the store. Refuses secrets and files outside the policy. | `snapshot capture`, `snapshot verify` |
| `governance.rs` | Reads a run's verification profile and skill catalog from its snapshot archive, never from the live bundle. | none |
| `bounded_fs.rs` | Opens files below a chosen directory without following links and reads at most a stated number of bytes. | none |

**State**

| Module | Responsibility | Commands |
|---|---|---|
| `artifact_store.rs` | The store: write a blob under its digest, never replace one, verify the digest on every read. | none (every `--store`) |
| `evidence.rs` | Evidence manifests bound to candidate, configuration and tool, with redaction and truncation recorded. | `evidence record`, `evidence verify` |
| `workspace.rs` | Creates, claims and cleans per-run workspaces; holds the lease. | `workspace create`, `workspace cleanup` |
| `ownership.rs` | The advisory file lock behind the lease and the journal owner, released when the owning process says so. | none |
| `candidate.rs` | Computes the candidate digest and the per-file digests of a workspace's `source` area. | `candidate inspect` |
| `journal.rs` | The durable record of attempts and workflow state; ownership generations; recovery of interrupted attempts. | `journal recover` |

**Actions**

| Module | Responsibility | Commands |
|---|---|---|
| `patch.rs` | Whole-file replacements with a required "before" digest per file; before and after blobs stored for recovery. | `patch schema`, `patch preview`, `patch apply`, `patch reconcile` |
| `executor.rs` | Runs one reviewed command inside the macOS sandbox with a cleared environment, bounded output, a deadline, and its own process group. | `command schema`, `command run` |
| `toolchain.rs` | Describes installed tools by absolute path and digest, so a check runs the reviewed compiler and no other. | `toolchain schema`, `toolchain inspect` |
| `checks.rs` | Turns the project's Cargo or CMake declarations into a typed build or test action, runs it, and classifies the result. | `check schema`, `check options-schema`, `check inspect`, `check plan`, `check run` |
| `verification.rs` | Decides which checks a run requires and whether journaled results satisfy them. | `verify schema`, `verify request-schema`, `verify evaluate` |

**Reasoning**

| Module | Responsibility | Commands |
|---|---|---|
| `reasoning.rs` | The reasoning request and reply types, and the scripted backend that returns a prepared answer only when the request digest matches. | `script schema`, `script request-schema`, `script check`, `script request-digest`, `script replay` |
| `feature_spec.rs`, `feature_spec/planner.rs` | Builds the specification request from operator input and the captured candidate; validates the returned draft; reports gaps. | `spec input-schema`, `spec draft-schema`, `spec schema`, `spec prepare`, `spec plan` |
| `task_plan.rs`, `task_plan/planner.rs` | Builds the planning request from a specification; validates the task graph; computes what a revision invalidates. | `plan input-schema`, `plan draft-schema`, `plan schema`, `plan prepare`, `plan generate` |
| `skills.rs` | Validates a skill package: manifest, files, size limits, provenance. | `skill schema`, `skill check` |
| `skills/selection.rs` | Chooses skill packages for a task from the frozen catalog and writes a skill lock. | `skill selection-schema`, `skill request-schema`, `skill select`, `skill verify-lock` |
| `context.rs` | Selects source files and artifacts a model may read, under an operator grant, and records what was selected. | `context schema`, `context select` |
| `review.rs` | The review draft type (observations only) and the digest of a set of dispositions. | `workflow review-schema`, `workflow disposition-digest` |
| `control.rs` | Cooperative cancellation and deadline for anything that waits on a backend. | none |

**Supervision**

| Module | Responsibility | Commands |
|---|---|---|
| `supervisor.rs` | Owns one workspace and its journal for a run; activates a plan; selects the next ready task; dispatches one packet; folds the result into the workflow state. | `workflow start`, `workflow status`, `workflow next`, `workflow step`, `workflow retry` |
| `supervisor/repair.rs` | Reads the failed check's evidence and opens a bounded repair cycle. | `workflow diagnose`, `workflow repair` |
| `supervisor/review.rs` | Builds the reviewer's request, records a review bound to the candidate, and applies dispositions. | `workflow review-prepare`, `workflow review`, `workflow review-dispose` |
| `supervisor/lifecycle.rs` | Stops a run and arbitrates between cancellation and unknown outcomes. | `workflow cancel` |
| `supervisor/completion.rs` | Derives `verified`, `incomplete` or `unresolved` from the records and writes the delivery bundle. | `workflow complete`, `workflow export` |

**Providers**

| Module | Responsibility | Commands |
|---|---|---|
| `provider.rs` | The provider-neutral event stream and its normalization into one response. No network code. | `provider schema`, `provider route-schema`, `provider normalize` |
| `provider/budget.rs` | Routes per role and the durable budget ledger: a request is reserved before it is sent. | `provider budget-schema`, `provider budget-status`, `provider replay` |
| `provider/security.rs` | The egress policy (which HTTPS endpoint, which credential file) and the credential vault. | `provider egress-schema`, `provider egress-check` |
| `provider/direct/mod.rs`, `anthropic.rs`, `openai.rs`, `sse.rs`, `continuation.rs` | The HTTPS connectors for the Anthropic Messages and OpenAI Responses APIs and their stream decoders. | `provider http-schema`, `provider wire-replay` |
| `provider/direct/live.rs` | The operator's host configuration for one live call and for the two-request smoke test. | `provider live-schema`, `provider live`, `provider smoke` |

The command list the CLI prints has 88 entries: the two options `--help` and `--version`, the five
daily commands (`help`, `init`, `skills`, `skill show`, `doctor`; `src/help.rs` and `src/kit.rs`)
and 81 engine commands. The CLI answers in JSON when asked:

```console
$ brainiac --version --json
{"schema":"brainiac-cli/v1","version":"0.5.0"}
```

`brainiac --json` prints a document with the same `schema` and a `commands` array.

## One run, from request to export

The diagram follows a feature through the engine. Each box is one or more commands. The right-hand
column says what the step leaves on disk. The directories it names are explained in the next
section.

```text
 target repository (read only)           bundle (operator's configuration)
          |                                        |
          v                                        v
 [1] brainiac inspect                     [2] brainiac blueprint validate
     inventory of the repository              brainiac blueprint check
          |                                        |
          +-------------------+--------------------+
                              v
 [3] brainiac snapshot capture ------------------------> store: one snapshot archive
                              |
                              v
 [4] brainiac workspace create ------------------------> workspaces/<run>/source, build, scratch
                              |
                              v
 [5] brainiac spec prepare    --> reasoning request ---> store: preparation, skill lock
     brainiac spec plan       <-- spec draft (reply) --> store: feature specification
                              |
                              v
 [6] brainiac plan prepare    --> reasoning request ---> store: preparation, skill lock
     brainiac plan generate   <-- task plan (reply) ---> store: task plan
                              |
                              v
 [7] brainiac workflow start --------------------------> journal: workflow state, sequence 1
                              |
          +-------------------+ repeat until no task is ready
          v
 [8] brainiac workflow next   --> the selected task and a reasoning request
          |
          |   a proposal comes back; the operator turns it into a packet and a grant
          v
 [9] brainiac workflow step
          |  a. packet matches the workflow position and the task
          |  b. grant names this exact action; policy allows it
          |  c. journal: attempt recorded as prepared, then running ---> journal
          |  d. the action runs:
          |       design  -> text stored as an artifact
          |       patch   -> files replaced in workspaces/<run>/source -> new candidate
          |       check   -> cargo or cmake/ctest in the sandbox, output captured
          |  e. journal: result and evidence digest recorded ---------> journal/artifacts
          v
      check failed? --> brainiac workflow diagnose, brainiac workflow repair --> back to [8]
          |
          v
[10] brainiac workflow review-prepare, brainiac workflow review
     a separate reviewer reply, admitted with a host review grant ---> journal
          |
          v
[11] brainiac workflow complete
     verified | incomplete | unresolved, computed from the journal and the store
          |
          v
[12] brainiac workflow export -------------------------> journal/artifacts: delivery bundle
     diff, mappings, identities and evidence; the target repository is not touched
```

What to notice:

- **The target repository is read in steps 1 and 3 and never again.** Everything after the
  snapshot works on the copy in the workspace.
- **Reasoning appears three times** (steps 5, 6 and 8 to 9, plus the review in step 10) and each
  time the same way: the engine builds a request, a backend returns a proposal, and the engine
  validates the proposal as data. With the scripted backend the reply comes from a script file
  whose entry carries the digest of the exact request it answers.
- **Every step is bound to the one before it by a digest.** The workspace names its snapshot. The
  specification names the candidate. The plan names the specification. A packet names the
  candidate, the configuration and the workflow sequence. Change any input and the later steps
  refuse to continue with the old one.
- **Export is local.** It writes a bundle into the journal's artifact directory. Merging the diff
  into the target repository is the operator's own action.

The procedure with every command, file and output is in
[run the offline loop](guides/run-the-offline-loop.md). The stages are explained in
[snapshots, workspaces and evidence](engine/snapshots-workspaces-evidence.md),
[planning](engine/planning.md), [actions and checks](engine/actions-and-checks.md) and
[supervision and completion](engine/supervision-and-completion.md).

## Where state lives on disk

The engine has no hidden state: no configuration in the home directory, no daemon, no cache. Every
command names the directories it uses, and the operator creates them. The engine refuses
directories that overlap, because a target that contained its own journal could rewrite its own
history.

| Directory | Flag | Holds | Written by |
|---|---|---|---|
| Target repository | `--project` | The project's own files. | Nobody. The engine only reads it. |
| Bundle | `--bundle` | Blueprint, workflow, plan, snapshot policy, governance files, skills. | The operator. |
| Store | `--store` | Immutable files named by digest: snapshot archives, skill locks, specification and plan preparations and results, context manifests, verification reports, evidence. | The engine; files are created read-only and never replaced. |
| Workspace root | `--root` | One directory per run. | The engine. |
| Journal | `--journal` | `state.db`, `owner.lock`, `artifacts/`. | The engine; one owner at a time. |
| Provider ledger | `--root` of the `provider` commands | A journal of its own, holding the budget records of one run. | The engine. |
| Credential vault | `vaultRoot` in the live configuration | Private credential files for `provider live` and `provider smoke`. | The operator. Never inside a repository. |
| Operator files | `--file`, `--grant`, `--request` | Grants, packets, scripts, decisions. | The operator. Must be outside the target, the workspace and the journal. |

Here is a real run directory after steps 3, 4 and 7 to 9 of the diagram. The paths are relative to
a scratch folder that holds `project`, `bundle`, `store`, `work` and `journal`:

```console
$ brainiac snapshot capture --project /tmp/demo/project --bundle /tmp/demo/bundle \
    --file blueprints/rust-native-planning.json --plan plans/feature.json \
    --policy policies/source.json --store /tmp/demo/store
{
  "configurationFiles": 15,
  "configurationSha256": "dd1cbc7713e4e947d35c8f4bee07f828c4ad3d50580e34e0747f02868a9a2664",
  "exclusions": [],
  "id": "22e4673ffc7e8a78cbcca7e53b6241d338a7925f03c068842147c1f8e2748f74",
  "schema": "brainiac-snapshot-receipt/v1",
  "sourceFiles": 5,
  "sourceSha256": "ea45254c1b15a04625f258f72abf71f338e4ec0e146530d7fa89e123b6a09427"
}
$ brainiac workspace create --root /tmp/demo/work --run demo --store /tmp/demo/store \
    --snapshot 22e4673ffc7e8a78cbcca7e53b6241d338a7925f03c068842147c1f8e2748f74
{
  "configuration": "dd1cbc7713e4e947d35c8f4bee07f828c4ad3d50580e34e0747f02868a9a2664",
  "device": 16777232,
  "inode": 129760460,
  "project": "/tmp/demo/project",
  "run": "demo",
  "schema": "brainiac-workspace/v1",
  "snapshot": "22e4673ffc7e8a78cbcca7e53b6241d338a7925f03c068842147c1f8e2748f74",
  "state": "ready"
}
```

After a workflow was started on that workspace and one design step ran:

```console
$ find work/demo -maxdepth 1 | sort
work/demo
work/demo/build
work/demo/lease
work/demo/owner.json
work/demo/scratch
work/demo/source
work/demo/supervisor-journal
$ find journal -maxdepth 1 | sort
journal
journal/artifacts
journal/owner.lock
journal/state.db
$ brainiac journal recover --root /tmp/demo/journal
{
  "attempts": [
    {
      "action": "action:design-1",
      "evidence": "4e5186826b93446453a80ece351d928de0ba51b2d74013537607e64f75dd97f6",
      "external_identity": null,
      "generation": 7,
      "id": "attempt:wf-204e5e68807bb7702456a1f067bdefe8e4b1e2eeeda0e6bf",
      "run": "run:demo",
      "state": "succeeded"
    }
  ],
  "generation": 10,
  "schema": "brainiac-journal/v1"
}
```

What the files are:

| Path | What it is |
|---|---|
| `work/.manager-lock` | Serializes workspace creation and cleanup. |
| `work/<run>/owner.json` | The workspace record (`brainiac-workspace/v1`): run, snapshot, project path, configuration digest. |
| `work/<run>/lease` | The lock file of the lease. |
| `work/<run>/source` | The copy of the snapshot's source files. Patches change it; checks read it. |
| `work/<run>/build`, `work/<run>/scratch` | The only places a sandboxed command may write. |
| `work/<run>/supervisor-journal` | Pins this workspace to one journal, so two journals cannot both drive it. |
| `journal/state.db` | SQLite in WAL mode with `synchronous=FULL` and `fullfsync=ON`. Tables `owner`, `attempts`, `events`, `workflow_heads`, `workflow_events`; schema version 2. |
| `journal/owner.lock` | The journal's single-owner lock. |
| `journal/artifacts/` | A store inside the journal: action records, design text, patch before and after blobs, command output, the delivery bundle. |

`generation` in the journal output counts how many times the journal has been opened by a new
owner. Every command that opens the journal is a new owner, and an attempt that was `running` when
the previous owner disappeared becomes `outcome_unknown`. That is how a crash is noticed instead of
hidden. The details are in
[snapshots, workspaces and evidence](engine/snapshots-workspaces-evidence.md) and
[supervision and completion](engine/supervision-and-completion.md).

## Trust boundaries

A trust boundary is a line where data crosses from a side the engine does not believe to a side it
does. On the believing side there must be a check.

| Source of data | Trusted? | What the engine does at the boundary |
|---|---|---|
| The operator's files: grant, packet, script, decision, live configuration | Yes | Requires them to be outside the target, workspace and journal (`untrusted_workflow_input`, `untrusted_context_input`). Binds each to one action or request by digest. |
| The engine's own code and the pinned toolchain | Yes | A tool is admitted by absolute path and SHA-256 (`executable_digest_mismatch`). |
| The bundle | Trusted as configuration, not as authority | Frozen into the snapshot; later reads come from the archive. A Blueprint can request effects and narrow paths; it cannot enlarge the operator's grant. |
| The target repository's content | No | Copied, never executed directly. Text from it enters a reasoning request labelled as untrusted data. Secret-looking files and bytes are excluded from snapshots and context. |
| A reasoning backend's reply (scripted or provider) | No | Decoded into a proposal, draft or refusal. A reply that claims to be evidence, a result or an approval is rejected (`expected_reasoning_proposal`). |
| Skill text | No | Loaded as inert text labelled "Untrusted skill text". A skill may list tools it would like; that list grants nothing. |
| Output of a build or test | No | Captured with a byte limit, redacted, stored as evidence. Its exit status is read by the engine; its text is never treated as an instruction. |
| The process a command starts | Partly | Runs in the sandbox with no network, a cleared environment, read access to listed source paths, write access to `build` and `scratch` only. The sandbox is qualified for reviewed, cooperating tools, not for hostile code. |
| A provider's network endpoint | No | Only an exact HTTPS endpoint from the egress policy is contacted; redirects and proxies are disabled; the credential is read from the vault by the connector and never placed in a request, a log or the environment. |

Effective authority is an intersection. An action is allowed only if the host scope, the project
scope, the run scope and the backend scope all contain its effects, its resources and its timeout:

```console
$ brainiac policy check --request examples/control/request.json --context examples/control/context.json
{
  "decision": {
    "action_digest": "170f229f7e2c81027e685c77129f0e0b57b69dfca1bdbee7157669d078a949b6",
    "allowed": true,
    "binding": "b3dd28b6010b87fc495b9b35ff0014ff591ffb5692d8eae8e159ece5e70012dd",
    "evaluated_at_ms": 1,
    "reason": "allowed",
    "schema": "brainiac-policy-decision/v1"
  },
  "evidence": null,
  "mode": "diagnostic-only"
}
```

The same request, edited to read `secrets/key.pem` while the context allows only `src`, is refused
with `"allowed": false` and `"reason": "outside_authority"`. `policy check` is a diagnostic: it
shows the decision and performs nothing. The full contract is in
[authority and policy](engine/authority-and-policy.md).

## What the engine depends on

| Dependency | Used for | Notes |
|---|---|---|
| Rust 1.96.0, edition 2024 | Building the crate. | Pinned in `rust-toolchain.toml`. |
| SQLite, bundled through the `rusqlite` crate | The journal and the provider ledger. | No system SQLite is needed. |
| libgit2, through the `git2` crate | Reading the target's Git root, revision and status. | At run time the engine does not start the `git` program and never writes to a repository. One unit test runs `git apply` in a temporary directory to check the exported diff format. |
| `reqwest` with rustls and bundled root certificates, `tokio` | The provider HTTPS connectors. | Used only by `provider live` and `provider smoke`. |
| `serde`, `serde_json`, `schemars`, `toml`, `sha2`, `tempfile`, `rustix`, `libc` | Encoding, schemas, hashing, safe file operations. | |
| macOS Seatbelt, through `/usr/bin/sandbox-exec` | Isolating every command and check. | See below. |
| The target's own tools: `cargo`, `cmake`, `ctest`, a compiler | Running checks. | Described by the operator in a toolchain file; nothing is installed by the engine. |

At run time the engine needs no service, no network (unless the operator runs a live provider
command) and no interpreter.

### The sandbox, and what it means off macOS

Seatbelt is the sandbox built into macOS. The engine starts each command as
`/usr/bin/sandbox-exec -p <profile> <executable> <arguments>`, where the profile denies file reads,
file writes, network access and starting other programs, and then allows exactly: executing the
reviewed executable, reading the listed source paths and system libraries, and writing the action's
`build` and `scratch` directories. There are two profile names, and a command document must name
the right one: `macos-reviewed-cooperative/v1` for `command run` and `macos-reviewed-toolchain/v1`
for checks. Anything else is refused with `unsupported_command_isolation`.

The engine has no second sandbox. The code decides by platform at compile time:

| Platform | What works | What does not |
|---|---|---|
| macOS | Everything. All integration tests run here; CI runs the engine job on macOS. | |
| Other Unix (Linux) | The source compiles the commands that need no sandbox: inspection, snapshots, workspaces, the store, the journal, patches, planning, the scripted backend, the provider commands. | `command run`, `check run`, and a `workflow step` that carries a command or a check return `unsupported_command_host` (`src/executor.rs`). There is no fallback to running without isolation. So a full loop with real build and test results cannot complete. |
| Windows | `--help`, `--version`, `protocol check`, `blueprint schema`, `blueprint validate`. | Every module that touches the file system is compiled for Unix only (`#[cfg(unix)]` in `src/lib.rs`). `inspect` returns `unsupported_host`; the other commands are not recognised. |

Only macOS is built and tested by this project. The Linux and Windows rows describe what the
source code gates; they were not run. No backlog task adds a sandbox for another system. The
supported-host matrix is a deliverable of BRC-061 (planned, not built).

The kit has no such limit. Its hooks are `bash` scripts; CI runs their tests on Linux as well as
macOS.

## The kit, in one paragraph

The kit is files, not a program. `kit/.claude/` holds 4 shared rules plus 7 rules for C++ and 6 for
Rust, 7 hooks (3 guards that can stop a tool call, 4 helpers that cannot), 35 skills, 22 slash
commands and 18 agents. It reaches a repository in one of two ways: copied in by
`brainiac init` (the kit is embedded in the `brainiac` binary; `eng/install-kit.sh` does the same
from a checkout), or loaded as the Claude Code plugin
`brainiac` through `.claude-plugin/marketplace.json`. The hooks serve both languages with one rule:
what a guard blocks is the same in every repository; what a guard lets through (deleting `build` or
`target`) depends on the repository's language. Start with [the kit overview](kit/overview.md);
the hooks are specified in [hooks](kit/hooks.md).

## What is not built

| Not built | State | Backlog task |
|---|---|---|
| A model provider driving the workflow. `provider live` makes one call and prints proposals; `workflow step` takes its proposals from the operator or from a script. | Planned | BRC-035 |
| Acceptance of the two HTTPS connectors against real accounts. The code and its offline tests exist. | Implemented, not verified | BRC-030, BRC-031 |
| Kit commands in the CLI, kit skill manifests, adapted-content provenance. | Planned | BRC-075, BRC-076, BRC-077 |
| Configurable roles, parallel workers, design and proof-of-concept workflows. | Planned | BRC-036 to BRC-043, BRC-071 |
| Benchmarking and profiling. | Planned | BRC-044 to BRC-049 |
| External integrations, release artifacts, deployment. | Planned | BRC-050 to BRC-057 |
| Delegating to Claude Code or Codex, an MCP server, packaged binaries with a supported-host matrix, beta qualification. | Planned | BRC-058 to BRC-066, BRC-072 |

The order and the state of each milestone are in [the roadmap](roadmap.md).

## What can go wrong

These are refusals you meet when the pieces are put together wrongly. Each one below is a JSON
document on standard error with exit code 2. All outputs are real.

**Two directories overlap.** The workspace root was placed inside the target repository:

```console
$ brainiac workspace create --root /tmp/demo/project --run demo2 --store /tmp/demo/store \
    --snapshot 22e4673ffc7e8a78cbcca7e53b6241d338a7925f03c068842147c1f8e2748f74
{
  "error": "overlapping_workspace_boundary",
  "schema": "brainiac-diagnostic/v1"
}
```

Keep the target, the store, the workspace root and the journal in four separate directories, none
inside another. The supervisor reports the same mistake as `overlapping_supervisor_state`.

**The project path is not the top of a Git working tree.** The engine does not search upward for a
repository, because the repository it found might not be the one you meant:

```console
$ brainiac inspect --project /tmp/demo/project/parser
{
  "error": "expected_git_worktree_root"
}
```

Pass the directory that contains `.git`.

**A run name is used twice.**

```console
$ brainiac workspace create --root /tmp/demo/work --run demo --store /tmp/demo/store \
    --snapshot 22e4673ffc7e8a78cbcca7e53b6241d338a7925f03c068842147c1f8e2748f74
{
  "error": "workspace_exists_or_unwritable",
  "schema": "brainiac-diagnostic/v1"
}
```

Choose a new run name, or remove the old workspace with `brainiac workspace cleanup`.

**A workflow command comes before the workflow exists.**

```console
$ brainiac workflow status --root /tmp/demo/work --run demo --journal /tmp/demo/journal --store /tmp/demo/store
{
  "error": "workflow_not_started",
  "schema": "brainiac-diagnostic/v1"
}
```

Run `brainiac workflow start` with the digest of a task plan first.

**An argument is missing, repeated or unknown.** Commands take exactly their documented flags:

```console
$ brainiac bogus --json
{"schema":"brainiac-cli/v1","error":"invalid_arguments"}
```

Other codes you are likely to meet, with the document that explains each:

| Code | Meaning | Explained in |
|---|---|---|
| `workspace_busy`, `journal_busy` | Another process holds the lease or the journal. | [snapshots, workspaces and evidence](engine/snapshots-workspaces-evidence.md) |
| `stale_candidate`, `stale_workflow_cursor` | The input names a candidate or a workflow position that is no longer current. | [supervision and completion](engine/supervision-and-completion.md) |
| `operator_action_mismatch` | The grant's action digest is not the digest of the packet's action. | [authority and policy](engine/authority-and-policy.md) |
| `reasoning_request_mismatch` | The script's entry does not carry the digest of the request being asked. | [planning](engine/planning.md) |
| `unsupported_command_host` | A command or check was dispatched on a host without the sandbox. | this page, "The sandbox" |
| `governance_not_configured` | `workflow complete` or `workflow export` ran on a snapshot whose Blueprint names no verification profile. | [supervision and completion](engine/supervision-and-completion.md) |

**Read next:** [the engine index](engine/README.md) for every command,
[the kit overview](kit/overview.md) for the other half, and [decisions](decisions.md) for why the
architecture is this way.
