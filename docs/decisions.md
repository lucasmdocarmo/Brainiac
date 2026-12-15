# Decisions

**Who this is for:** an engineer who wants to know why Brainiac is built the way it is, or who is
about to make a design choice that later readers will need to understand.

This page holds the project's architecture decision records, ADR-001 to ADR-029. It first explains
what such a record is, how to read one and how to add one. An index follows, then the records
themselves. After reading it you can find the decision behind a rule in the code, tell a decision
that is in force from one that is still a proposal, and write a new record in the same form.

## Terms

| Term | Meaning on this page |
|---|---|
| Decision record (ADR) | A short, dated text that states one design choice, the situation that forced it and what follows from it. ADR stands for "architecture decision record". |
| Status | How far the decision has come: `Proposed` (a direction, not yet accepted against evidence), `Accepted` (in force), `Superseded` (replaced by a later record, which it names). |
| Contract | Something other code or other people rely on staying the same: a schema name such as `brainiac-patch/v1`, a file format, an exit code, a limit, a rule about who may do what. |
| Task | An entry in the backlog, [`planning/tasks.json`](../planning/tasks.json), with an identifier `BRC-nnn`. Many records name the tasks that implement them. |
| Evidence record | A file under [`planning/records/`](../planning/records/README.md) that lists the commands run when a task was closed and what they returned. |
| Milestone | A group of tasks with one demonstrable result: M0 to M7 for the engine, K1 for the kit. |
| Engine | The Rust program `brainiac` and its library. |
| Kit | The rules, skills, slash commands, agents and hooks under `kit/`. |
| Host | The operator's side of a run: the engine's own code and the operator's files, as opposed to a model or the target repository. |
| AIDEN, MAIVEN | Two earlier projects by the same owner that Brainiac studied as references. No code of theirs is in this repository. |

## What a decision record is, and why the project keeps them

Code shows what was built. It does not show what was rejected, or which sentence in a design is a
promise and which is an accident. A decision record fills that gap. It is written when the choice
is made, by the person who made it, and it stays as it was written.

That last point matters most. **A record is not edited to match later code.** If the project
changes its mind, a new record says so and names the one it replaces. A reader can then trust that
ADR-015 says today what it said on the day the patch format was accepted.

For that reason the decision text of ADR-001 to ADR-026 below is the original text. Two things were
added around it and are marked as additions: a line "In plain words" above each record, and a line
"Where it stands" below it that gives the state of the implementing tasks in the backlog. Links
were re-pointed to the current documents. Nothing that was decided was changed.

## How to read a record

Each record has the same parts:

| Part | What it tells you |
|---|---|
| Title | The choice in a few words. |
| In plain words | One sentence for a reader who does not know the vocabulary yet. Added for this page; not part of the record. |
| Status | `Proposed`, or `Accepted` with the scope and the date. Four records (ADR-023 to ADR-026) were written without a status word; their line says so. |
| Decision text | The record itself. Dense by design: it lists exact contract statements. Read it with the linked engine document open. |
| Where it stands | Which backlog tasks implement the decision and their status today. Added for this page; computed from `planning/tasks.json`. |

Three reading rules:

- **`Proposed` does not mean "not built".** Several proposed records describe directions that the
  code already follows (the JSON Blueprint of ADR-004, for example). `Proposed` means the record
  was never formally accepted against evidence. "Where it stands" says what exists.
- **`Accepted` is scoped.** "Accepted for M1" or "Accepted for BRC-017" means accepted for that
  milestone or task and for the host it was tested on. It is not a claim about other hosts.
- **A sentence that begins "This does not ..." or "No ... is claimed" is part of the contract.**
  The records are careful about what was not shown. Those limits are as binding as the positive
  statements.

A record uses terms that the engine documents define. The shortest path to the vocabulary is the
terms table in [architecture](architecture.md#terms).

## How to add a record

Add a record when a change does one of these: alters a contract, chooses between real
alternatives that a later reader would otherwise have to rediscover, changes the scope of the
product, or reverses an earlier record. A bug fix or a refactoring that keeps every contract needs
no record.

1. Copy the form in [`templates/architecture-decision.md`](../templates/architecture-decision.md).
   It asks for the context, the options weighed, the decision, and how it is verified.
2. Take the next free number. Numbers are never reused and records are never reordered.
3. Write the context as facts: what exists, what is measured, what is assumed. Keep the three
   apart.
4. State the decision as sentences that can be checked. "Patches are whole-file replacements with
   a required digest per file" can be checked. "Patches are safe" cannot.
5. Write what the decision does not cover and what would reopen it.
6. Name every task, example and stored format the decision affects.
7. Append the record at the end of this page, add its row to the index, and run
   `bash eng/check-docs.sh`.
8. If the record replaces an earlier one, change only the status line of the earlier record to
   `Superseded by ADR-NNN`. Leave its text alone.

A decision about the kit's hooks is kept with the kit, in
[`kit/.claude/knowledge/decisions/`](../kit/.claude/knowledge/decisions/template.md), because it
ships into every repository that installs the kit. This page links to it; see ADR-027.

The first accepted records also set a maintenance rule for all later ones. It is quoted here from
the records:

> The M0 closeout records the core toolchain, dependencies, supported host controls, durability
> settings, CLI protocol and threat model. Provider versions, token budgets, network policy, target
> toolchains, performance thresholds and deployment environments are project/run settings, not
> universal constants. Every decision change must identify affected tasks, examples and persisted
> formats.

## Index

| Record | Title | Status | In plain words |
|---|---|---|---|
| [ADR-001](#adr-001-native-core-and-language) | Native core and language | Accepted | The engine is one Rust program and library. It serves C++ and Rust projects through adapters and keeps each project's own compiler settings. |
| [ADR-002](#adr-002-one-modular-process-before-a-distributed-platform) | One modular process before a distributed platform | Proposed | Start with one process and one worker that changes files. Add parallel work later, and a distributed system only when measurements demand it. |
| [ADR-003](#adr-003-brainiac-owns-the-loop) | Brainiac owns the loop | Proposed | The engine runs the loop and makes the decisions; a model only proposes. Handing work to another agent's CLI is optional. |
| [ADR-004](#adr-004-one-canonical-blueprint-format) | One canonical Blueprint format | Proposed | A project is configured in one JSON format, `brainiac/v1`, with no scripting inside. |
| [ADR-005](#adr-005-persist-intent-and-evidence-expose-uncertainty) | Persist intent and evidence; expose uncertainty | Accepted | Record what is about to happen before doing it, store every result under its SHA-256, and report an outcome as unknown when it is unknown. |
| [ADR-006](#adr-006-preserve-client-engineering-choices) | Preserve client engineering choices | Proposed | Find out which tools and standards the project already uses and keep them. Never move a project to something else. |
| [ADR-007](#adr-007-correctness-before-performance-claims) | Correctness before performance claims | Proposed | A run is verified by checks tied to requirements and by review. A statement about performance needs a measurement. |
| [ADR-008](#adr-008-native-cli-is-the-product-boundary) | Native CLI is the product boundary | Proposed | The command line is the product's interface. No web interface and no cloud service is required. |
| [ADR-009](#adr-009-deploy-only-the-reviewed-artifact-to-the-named-environment) | Deploy only the reviewed artifact to the named environment | Proposed | A deployment applies one reviewed artifact to one named environment, under authority given for exactly that. |
| [ADR-010](#adr-010-reference-adaptation-and-provenance) | Reference adaptation and provenance | Proposed | Learn mechanisms from the reference projects, write original code, and record where anything imported comes from before it is included. |
| [ADR-011](#adr-011-versioned-local-skills-with-enforced-action-boundaries) | Versioned local skills with enforced action boundaries | Proposed | A skill is a local, versioned package of Markdown files, frozen by digest for each run. It can ask for tools and can never grant them. |
| [ADR-012](#adr-012-deliver-a-verified-vertical-slice-before-expanding-scope) | Deliver a verified vertical slice before expanding scope | Proposed | Build one complete, verified path through the product before widening it. |
| [ADR-013](#adr-013-scoped-macos-process-and-isolation-backend) | Scoped macOS process and isolation backend | Accepted | On macOS each action runs in its own process group under the system sandbox, and only requirements the sandbox can enforce are admitted. |
| [ADR-014](#adr-014-initial-journal-and-skill-contract-boundaries) | Initial journal and skill contract boundaries | Accepted | A journal has one owner and one active action. An attempt is never reused, and recovery never starts work. Skills are exact versions from local paths. |
| [ADR-015](#adr-015-qualified-local-command-and-patch-scope) | Qualified local command and patch scope | Accepted | The exact sandbox profile for commands, the patch format, and the rule that a grant comes from an operator-owned file bound to one action. |
| [ADR-016](#adr-016-deterministic-proposal-only-reasoning-fixtures) | Deterministic proposal-only reasoning fixtures | Accepted | A scripted backend replays prepared answers matched by request digest. It can produce proposals, drafts and refusals, and nothing else. |
| [ADR-017](#adr-017-reviewed-native-toolchain-checks) | Reviewed native toolchain checks | Accepted | Build and test tools run under a second sandbox profile with executables pinned by hash. The project's Cargo and CMake settings are kept. |
| [ADR-018](#adr-018-frozen-verification-profiles-and-reproducible-skill-locks) | Frozen verification profiles and reproducible skill locks | Accepted | Verification profiles and skill catalogs are frozen into the snapshot. Required checks are computed by fixed rules, and a skill selection can be reproduced. |
| [ADR-019](#adr-019-proposal-only-structured-feature-specifications) | Proposal-only structured feature specifications | Accepted | A model drafts a feature specification. The operator's input and the project's settings stay outside what the model may change. |
| [ADR-020](#adr-020-bound-task-graphs-immutable-revisions-and-native-engineering-packs) | Bound task graphs, immutable revisions and native engineering packs | Accepted | A task plan is a validated graph bound to its specification. Each revision is immutable. Five native skill packages ship with the engine. |
| [ADR-021](#adr-021-durable-single-worker-supervision-and-conservative-recovery) | Durable single-worker supervision and conservative recovery | Accepted | The supervisor owns the workspace and the journal together, records its intent before every effect, and treats interrupted work conservatively. |
| [ADR-022](#adr-022-bounded-repair-host-attested-review-and-cancellation-arbitration) | Bounded repair, host-attested review and cancellation arbitration | Accepted | Repair is bounded and stops early. A review counts only with an attestation from the host. An unknown outcome outranks a cancellation. |
| [ADR-023](#adr-023-evidence-derived-completion-and-immutable-local-delivery) | Evidence-derived completion and immutable local delivery | Recorded with BRC-026 | Whether a feature is complete is computed from recorded evidence. Export writes a local, immutable bundle and changes nothing else. |
| [ADR-024](#adr-024-proposal-only-stream-normalization-durable-budgets-and-explicit-context) | Proposal-only stream normalization, durable budgets and explicit context | Recorded with BRC-029/032/033 | Provider output is normalized into proposals. The host keeps the routes and a durable budget ledger. Context for a model is selected under an exact grant. |
| [ADR-025](#adr-025-transport-owned-credentials-and-explicit-egress-admission) | Transport-owned credentials and explicit egress admission | Recorded with BRC-034 | Credentials are private files read by the transport, and a provider is contacted only at an endpoint the egress policy names. |
| [ADR-026](#adr-026-native-direct-providers-and-bounded-stateless-continuations) | Native direct providers and bounded stateless continuations | Recorded with BRC-030/031 | Anthropic and OpenAI are reached through one native HTTPS stack with strict limits. A continuation is bound to the complete exchange. |
| [ADR-027](#adr-027-one-repository-and-one-kit-for-c-and-rust) | One repository and one kit for C++ and Rust | Accepted | The engine and the kit are one product in one repository under one version number, and the kit is one tree for both languages. |
| [ADR-028](#adr-028-daily-commands-and-the-kit-inside-the-binary) | Daily commands and the kit inside the binary | Accepted | `brainiac init`, `skills`, `skill show`, `doctor` and `help` are short, default to the current folder, and install the kit from a copy embedded in the binary. |
| [ADR-029](#adr-029-a-pinned-tool-may-be-up-to-1-gib) | A pinned tool may be up to 1 GiB | Accepted | The largest tool file the engine hashes and pins is 1 GiB, up from 256 MiB, because Apple's `clang` for two processor architectures is 277 MiB. |

## The records

### ADR-001: Native core and language

**In plain words:** The engine is one Rust program and library. It serves C++ and Rust projects
through adapters and keeps each project's own compiler settings.

**Status:** Accepted (for M1, on 2026-10-31).

Build one Rust CLI and reusable core library using the pinned 1.96.0 development toolchain.
Implement C++ and Rust project adapters against the same core. Preserve the client's compiler
settings, language standard and MSRV.

Rust satisfied the ownership, process cancellation, typed protocol and embedded storage criteria on
the foundation host. The verified native skeleton already provides the implementation baseline.
Reopen the choice if an essential host or dependency requirement cannot be met. [M0 decision
evidence](../planning/records/BRC-067.md)

**Where it stands:** BRC-001, BRC-003 and BRC-067 are verified.

### ADR-002: One modular process before a distributed platform

**In plain words:** Start with one process and one worker that changes files. Add parallel work
later, and a distributed system only when measurements demand it.

**Status:** Proposed.

One supervisor, embedded persistence, one mutating worker initially. Parallel read-only analysis
follows, then isolated patch workers. Revisit distribution only for measured capacity or deployment
requirements. No Kubernetes service fleet is needed to implement a local feature.

**Where it stands:** BRC-020 is verified; BRC-040 and BRC-041 are planned, not built.

### ADR-003: Brainiac owns the loop

**In plain words:** The engine runs the loop and makes the decisions; a model only proposes. Handing
work to another agent's CLI is optional.

**Status:** Proposed.

Direct provider APIs are the primary mode; models propose actions and Brainiac evaluates authority
and completion. Host-CLI delegation is an optional backend with explicit limitations. Reusing the
MAIVEN pattern without this boundary would leave acceptance and execution control largely in the
host agent.

**Where it stands:** BRC-017 and BRC-029 are verified; BRC-030 and BRC-031 are implemented, not
verified; BRC-035 and BRC-058 are planned, not built.

### ADR-004: One canonical Blueprint format

**In plain words:** A project is configured in one JSON format, `brainiac/v1`, with no scripting
inside.

**Status:** Proposed.

JSON `brainiac/v1` project configuration and separately versioned plan artifacts. Defer TOML/YAML
authoring frontends until semantics and validation are stable. AIDEN YAML import produces a reviewed
draft with explicit diagnostics, not silently executable configuration. No embedded scripting.

**Where it stands:** BRC-007 and BRC-008 are verified; BRC-060 is planned, not built. No TOML or
YAML frontend exists.

### ADR-005: Persist intent and evidence; expose uncertainty

**In plain words:** Record what is about to happen before doing it, store every result under its
SHA-256, and report an outcome as unknown when it is unknown.

**Status:** Accepted for M1 (on 2026-10-31).

Adopt SQLite WAL and SHA-256-addressed artifact files in an exclusively owned local store. Commit
intent, write and sync a same-directory temporary file, check the digest, rename it, sync the
directory, then commit the result and digest in one transaction. Use an artifact during recovery
only after its bytes match the recorded digest. Reconcile prepared actions and retain ambiguous
external outcomes. [Crash trials](../planning/records/BRC-005-073.md) ·
[Acceptance](../planning/records/BRC-067.md)

The tested writer used SQLite 3.46.0 with `BEGIN IMMEDIATE`, `journal_mode=WAL`, `synchronous=FULL`
and `fullfsync=ON`. Each worker owned its fresh private store exclusively. Production requires an
enforced ownership claim before modifying files or collecting orphans. SQLite transaction locking
alone does not serialize the whole database-plus-file sequence. Content reuse must verify an
existing blob before referencing it.

**Upgrade and backup policy.** Store a schema version, reject unknown versions and perform
migrations in a transaction under exclusive ownership. Before migration, quiesce writers, complete a
WAL checkpoint, close connections and back up the database and all referenced blobs as one
generation. Retain the previous generation until a restored copy passes schema, integrity and digest
checks. An interrupted migration or failed restore check blocks opening the new generation.
Backup/restore and migration execution remain untested.

The experiment covers process death at named boundaries on the tested Mac. It provides no hardware
power-loss, kernel-crash, network-filesystem, concurrent-writer or exactly-once external-effect
guarantee. Artifact files used Rust file and directory sync calls. The SQLite fullfsync setting
applies to SQLite operations.

**Where it stands:** BRC-005, BRC-013 and BRC-014 are verified. Backup, restore and migration
between store generations stay untested, as the record says; the journal migrates its own schema
from version 1 to 2 (ADR-021).

### ADR-006: Preserve client engineering choices

**In plain words:** Find out which tools and standards the project already uses and keep them. Never
move a project to something else.

**Status:** Proposed.

Detect and respect language standards, Rust MSRV, build/test tools, CI, package sources, deployment
and formatting. Defaults apply only to new projects with no established choice. Unsupported tools
produce diagnostics and adapter requirements; they do not trigger a framework migration.

**Where it stands:** BRC-010, BRC-021 and BRC-022 are verified; BRC-057 is planned, not built.

### ADR-007: Correctness before performance claims

**In plain words:** A run is verified by checks tied to requirements and by review. A statement
about performance needs a measurement.

**Status:** Proposed.

Requirement-linked checks, independent review disposition and revision-bound evidence determine
verification. Performance profiles require measurement and workload-specific conclusions. Sanitizer,
static-analysis and benchmark successes are bounded evidence. Avoid speculative optimization,
blanket benchmark gates and invented SLOs.

**Where it stands:** BRC-023, BRC-025 and BRC-026 are verified; BRC-044 and BRC-049 are planned, not
built.

### ADR-008: Native CLI is the product boundary

**In plain words:** The command line is the product's interface. No web interface and no cloud
service is required.

**Status:** Proposed.

Human-readable output and a versioned machine protocol, optional MCP server and Claude/Codex
integration. No mandatory web UI or cloud control plane. External provider hosts may have their own
implementation/runtime; Brainiac does not bundle or require them for direct API mode.

**Where it stands:** BRC-003 and BRC-004 are verified; BRC-058 and BRC-059 are planned, not built.

### ADR-009: Deploy only the reviewed artifact to the named environment

**In plain words:** A deployment applies one reviewed artifact to one named environment, under
authority given for exactly that.

**Status:** Proposed.

Separate deployment plan and apply actions, identity-bound authority, explicit health/recovery
checks. Existing authorization can cover repeated actions within its exact scope; approval is not
repeated mechanically. Local development permission does not imply production infrastructure
changes.

**Where it stands:** BRC-055 and BRC-056 are planned, not built.

### ADR-010: Reference adaptation and provenance

**In plain words:** Learn mechanisms from the reference projects, write original code, and record
where anything imported comes from before it is included.

**Status:** Proposed.

Use architectural mechanisms learned from local AIDEN/MAIVEN sources and write original native
implementations. Keep source observations and new design choices distinct. Do not copy source,
credentials, customer configuration or proprietary templates by default. A deliberate source import
needs provenance/license compatibility recorded before inclusion. Do not assign Brainiac a
distribution license without the owner's choice.

**Where it stands:** BRC-001 is verified; BRC-077 is planned, not built. The skill loader accepts
only `"reuse": "original"` (`src/skills.rs`). The repository has no licence file; that choice is the
owner's.

### ADR-011: Versioned local skills with enforced action boundaries

**In plain words:** A skill is a local, versioned package of Markdown files, frozen by digest for
each run. It can ask for tools and can never grant them.

**Status:** Proposed.

Native-validated local skill manifests plus Markdown instruction/reference files. Resolve selected
packages deterministically and freeze versions/content digests with each run. Skills request tools
but never grant authority or execute embedded scripts. The initial offline loop includes a small
canonical skill set; broader roles and behavioral evaluation follow. Optional host exports preserve
the same source packages and report compatibility gaps without modifying global configuration. Tasks
BRC-068–072 implement this lifecycle; BR-23 tracks acceptance. See [skills and
agents](engine/skills-and-agents.md).

**Where it stands:** BRC-068, BRC-069 and BRC-070 are verified; BRC-071 and BRC-072 are planned, not
built.

### ADR-012: Deliver a verified vertical slice before expanding scope

**In plain words:** Build one complete, verified path through the product before widening it.

**Status:** Proposed.

Foundation experiments and early native checks precede controlled actions, then a complete offline
C++/Rust feature loop, then live providers. Use checked bounded-integer parsing as the first
equivalent target fixture; reserve concurrency and performance scenarios for later gates. Milestone
order and task dependencies govern work, not numerical task ID order. BRC-073 establishes the
initial check baseline and BRC-062 expands it. The [execution plan](roadmap.md) defines the sequence
and evidence boundaries.

**Where it stands:** BRC-028 and BRC-073 are verified; BRC-062 is planned, not built.

### ADR-013: Scoped macOS process and isolation backend

**In plain words:** On macOS each action runs in its own process group under the system sandbox, and
only requirements the sandbox can enforce are admitted.

**Status:** Accepted for M1 (on 2026-10-31).

On the qualified macOS host, keep one owned process group per supervised action, bound combined
output, and terminate and reap the group on cancellation or deadline. Admit only actions whose
filesystem, network and process requirements can be enforced by the selected backend. Use the macOS
sandbox profile mechanism within its tested scope. Reject a requirement for session escape
containment, general read confinement or any other unverified capability before dispatch. Qualify
changes to the OS or backend through explicit positive and negative controls. The M0 probe is the
reference experiment for BRC-015. [Capability matrix](../planning/records/BRC-067.md)

**Where it stands:** BRC-006 and BRC-015 are verified.

### ADR-014: Initial journal and skill contract boundaries

**In plain words:** A journal has one owner and one active action. An attempt is never reused, and
recovery never starts work. Skills are exact versions from local paths.

**Status:** Accepted for local M1 on 2026-11-06.

The journal has one live owner and one active action at a time. Running or unresolved outcomes block
further dispatch in that journal. A run/action pair has one stable attempt. Revised or explicitly
retried work uses a new action identity, preserving previous evidence. Recovery never dispatches.
Reconciliation requires matching typed evidence and a trusted observer's assertion that old work can
no longer act.

Skills use exact release versions, explicitly selected local bundle paths and original-content
provenance in v1. Tool requests remain data evaluated under the existing authority contract.
Selection/context loading and imported package policies follow in their own tasks. These bounds
preserve the sequential M1 design while making failure and dependency behavior explicit.
[Verification](../planning/records/BRC-014-068.md)

**Where it stands:** BRC-014 and BRC-068 are verified.

### ADR-015: Qualified local command and patch scope

**In plain words:** The exact sandbox profile for commands, the patch format, and the rule that a
grant comes from an operator-owned file bound to one action.

**Status:** Accepted for M1 closeout on 2026-11-06.

Extend ADR-013 with the tested macos-reviewed-cooperative/v1 profile: selected content-read roots,
explicit system runtime allowances, selected writable build/scratch leaves, read-only source,
network denial and exact executable admission. A host review attestation binds the complete action.
The backend uses a trusted fixed process-group keeper to preserve group ownership across worker
exit, and terminates cooperating descendants on normal exit, deadline or cancellation. This does not
qualify arbitrary build scripts, group/session escape or a general hostile-code boundary. M2
compiler adapters must qualify their own required execution profiles before dispatch.

Adopt brainiac-patch/v1 full-file UTF-8 replacements with candidate/per-file hashes, ASCII relative
paths, existing parent directories, bounded proposals and recorded before/after blobs. Each
replacement is synced; the entire multi-file action is not atomic. A mixed candidate remains
unknown. Reconciliation observes exact recorded boundaries and never performs implicit replay or
rollback.

The CLI imports only an explicitly selected operator-owned grant bound to an exact action, uses the
live host clock, and keeps grants/state outside target/workspace roots. Additional authenticated
approvals remain a native host API responsibility; the CLI cannot deserialize them from project
JSON. Executables and host state must remain trusted through launch. No same-privilege hostile-host
guarantee is claimed.

Affected contracts: command/v1 action operation, brainiac-command/v1, brainiac-patch/v1,
candidate/preview/result records and operator grant input. Existing check/v1 remains the future
compiler-adapter operation. M1 task statuses are verified; M2 task acceptance remains unchanged.
[Executed controls](../planning/records/BRC-015-016.md) · [Full
contract](engine/actions-and-checks.md) · [M1 decision](../planning/records/M1-CLOSEOUT.md)

**Where it stands:** BRC-015 and BRC-016 are verified.

### ADR-016: Deterministic proposal-only reasoning fixtures

**In plain words:** A scripted backend replays prepared answers matched by request digest. It can
produce proposals, drafts and refusals, and nothing else.

**Status:** Accepted for BRC-017 on 2026-11-06.

Scripted turns match canonical request digests and normalize raw output through the existing
action-proposal ingress. Additional reasoning frames contain only untrusted Plan drafts or refusals.
Result/evidence/approval frames are rejected. The script owns only bounded bytes and a cursor;
authority, dispatch, durable scheduling and completion remain outside it.

Mismatch leaves the cursor unchanged; matched invalid/refusal output consumes a turn. Exact script
and raw-response byte identities accompany the normalized receipt. No model text or synthetic
failure observation becomes trusted evidence. New contracts are brainiac-script/v1,
brainiac-reasoning-request/v1, brainiac-reasoning-requests/v1 and brainiac-reasoning/v1. CLI replay
is diagnostic data production, not workflow replay. BRC-018/BRC-019 own richer specification/plan
semantics; BRC-020 owns scheduling and persistence; BRC-029 owns live transport/stream
normalization. [Contract](engine/planning.md)

**Where it stands:** BRC-017 is verified.

### ADR-017: Reviewed native toolchain checks

**In plain words:** Build and test tools run under a second sandbox profile with executables pinned
by hash. The project's Cargo and CMake settings are kept.

**Status:** Accepted for BRC-021/BRC-022 on 2026-11-06.

Add macos-reviewed-toolchain/v1 as a separate execution profile with explicitly admitted SDK/module
reads, hash-pinned installed executables and generated build/scratch executables. Every added
resource requires all effective scopes and the exact host review attestation. The host owns
immutable toolchain paths and reviews cooperating project scripts/tests; hostile-code or
process-group escape containment is not claimed. Other hosts remain unsupported. Legacy command
execution retains its existing profile.

Cargo preserves declared pins/edition/MSRV and lockfile policy, uses fresh isolated build/scratch
directories and fails offline when dependencies are unavailable. CMake preserves existing
commands/presets and compiler settings; verified configure/build prerequisites and generated-tree
identities prevent stale build evidence. Native normalization cannot advance feature completion by
itself. Bounds, runtime qualifications, un-hashed SDK/library assumptions and commands are in
[Project checks](engine/actions-and-checks.md).

**Where it stands:** BRC-021 and BRC-022 are verified.

### ADR-018: Frozen verification profiles and reproducible skill locks

**In plain words:** Verification profiles and skill catalogs are frozen into the snapshot. Required
checks are computed by fixed rules, and a skill selection can be reproduced.

**Status:** Accepted for BRC-023/BRC-069 on 2026-11-06.

Extend Blueprints with optional bundle-root-relative governance references. Capture includes
verification profiles, skill catalogs and validated package/reference bytes; runtime evaluation and
selection read only the verified archive. Existing Blueprints without governance retain their
canonical identity.

Required checks are a deterministic union of Blueprint gates, native baseline, requirement mappings
and risk rules. Reports verify host-journaled native results and retain blocking states. They expose
checksSatisfied, not whole-feature completion or review authority. Host-selected expected action
mappings are identity-bound; a future supervisor owns retry selection. Docs-only applicability uses
explicit source-diff classification and cannot remove requirement-linked checks.

Skill catalogs resolve exact versions, applicability, dependencies, declared conflicts and bounded
references. Immutable run/task/candidate/configuration locks supply inert reasoning context and
never grant tools. Missing required content and context overflows fail. Natural-language conflict
detection, token budgeting, behavioral packs and independent review remain separate tasks.
[Contracts and limitations](engine/actions-and-checks.md)

**Where it stands:** BRC-023 and BRC-069 are verified. Skill selection is described in [skills and
agents](engine/skills-and-agents.md).

### ADR-019: Proposal-only structured feature specifications

**In plain words:** A model drafts a feature specification. The operator's input and the project's
settings stay outside what the model may change.

**Status:** Accepted for BRC-018 on 2026-11-06.

Add specify/spec_draft to the shared reasoning boundary and a native planner that binds explicit
operator input, current captured-candidate discovery and frozen planner-skill context. Preserve
project declarations, verification policy and operator constraints outside the model-owned draft.
Model assumptions, setting changes and unresolved questions cannot become operator decisions.

Generate an immutable brainiac-feature-spec/v1 artifact with typed requirement/acceptance structure,
provenance, identities and a separate gap report. Gap-free means structurally ready for further
review/planning, not approval, adequate tests or whole-feature completion. Keep legacy protocol
records unchanged. Current generation uses the deterministic scripted backend; BRC-019 task-graph
admission and live-provider transport remain separate work. [Contracts and
limits](engine/planning.md)

**Where it stands:** BRC-018 is verified.

### ADR-020: Bound task graphs, immutable revisions and native engineering packs

**In plain words:** A task plan is a validated graph bound to its specification. Each revision is
immutable. Five native skill packages ship with the engine.

**Status:** Accepted for BRC-019/BRC-070 on 2026-11-07.

Consume complete current BRC-018 specification results and frozen project/skill inputs before
requesting a structured task_plan. Keep the richer runtime graph distinct from legacy protocol Plan
records and BRC-008 frozen template plans. Validate dependency references, criterion coverage,
role/output contracts, protected checks and proposed budgets before persisting an unapproved draft.

Each explicit revision references an immutable predecessor. Compute affected task/dependency closure
across both graphs; changed context invalidates all task work conservatively. Retained definitions
do not establish reusable execution evidence. No active-head mutation or task execution occurs here;
the supervisor must consume invalidations and retain exact evidence bindings.

Ship five original native skill packages with language/role applicability and immutable content
identities. Validate selection and proposal boundaries in both offline language fixtures, alongside
real native build/test evidence. This is contract/integration qualification, not live-model
adherence or independent review. Preserve existing standard/MSRV, checks, permissions and
runtime-free Markdown instructions. [Task planning](engine/planning.md) · [Native
skills](engine/skills-and-agents.md)

**Where it stands:** BRC-019 and BRC-070 are verified.

### ADR-021: Durable single-worker supervision and conservative recovery

**In plain words:** The supervisor owns the workspace and the journal together, records its intent
before every effect, and treats interrupted work conservatively.

**Status:** Accepted for BRC-020 on 2026-11-07.

Own both the workspace lease and journal across scheduling/dispatch. Atomically pin a workspace to
one canonical journal and migrate journal schema 1 to 2 with hashed workflow heads and append-only
events. Generation-bound opaque tickets, persisted cursors and normal adapter policy guard every
dispatch. Commit workflow intent before effects and fold observed journal results afterward.

Current plans select work deterministically; role/check/output guards cannot be overridden by model
responses. Retain task/run time and attempt budgets, explicit classified retry decisions and all
prior evidence. Plan revisions conservatively reset execution state without resetting run budgets. A
stored design is an unreviewed artifact, not approval; reviewer and other unsupported required
checks stay blocked.

Reconcile prepared/no-dispatch/terminal windows separately. Interrupted patches require exact
candidate evidence. Publish process-group identity before the reviewed worker starts; observe group
absence without killing potentially reused PIDs. Live/indeterminate groups and unsupported external
identities remain blocking. Missing original process results become cancellation, never manufactured
success. [Supervisor contract](engine/supervision-and-completion.md)

**Where it stands:** BRC-020 is verified.

### ADR-022: Bounded repair, host-attested review and cancellation arbitration

**In plain words:** Repair is bounded and stops early. A review counts only with an attestation from
the host. An unknown outcome outranks a cancellation.

**Status:** Accepted for BRC-024/BRC-025/BRC-027 on 2026-11-07.

Keep the single mutating owner. Repair consumes complete current native failure evidence, reserves
task/run budgets and persists cycle history before permitting a corrected patch. Require fresh
checks after changes. Stop on no candidate progress, repeated native failure class or exhausted
attempts. Preserve all failed evidence; conservative early stopping is preferable to an unbounded
heuristic loop.

Review uses a distinct observation-only response and reviewer context containing exact candidate,
specification and verified check evidence. Only a separately authenticated host attestation can
authorize the native review record or false-positive disposition. Session labels in a model response
grant nothing. Findings and uncertainty block; fixes require new candidate evidence and re-review.
This supplies a review gate, not an action approval or whole-feature completion predicate.

Reasoning transports receive cooperative cancellation/deadline control and no tools. Persist
reasoning intent before entry; discard late output and preserve interrupted state. On run
cancellation, retain already committed action results, drain owned processes and observe group
absence with a bounded wait. Unknown outcomes outrank cancellation status until reconciled. Do not
signal reused process identities, silently restart a stopped run or claim hostile-code/live-provider
qualification. [Detailed contract](engine/supervision-and-completion.md)

Owner-lock qualification for ADR-022: a controlled fork-to-exec fixture reproduced a released
parent's flock being retained by a child's inherited descriptors despite CLOEXEC. Explicit
owner-PID-guarded unlock now defines workspace/journal authority lifetime. Active owners remain
exclusive; no contention retry or test serialization masks the issue.

**Where it stands:** BRC-024, BRC-025 and BRC-027 are verified.

### ADR-023: Evidence-derived completion and immutable local delivery

**In plain words:** Whether a feature is complete is computed from recorded evidence. Export writes
a local, immutable bundle and changes nothing else.

**Status:** No status word was written in this record. It was recorded with BRC-026.

BRC-026 derives whole-feature completion from the active task/specification graph, current native
build/test evidence, frozen verification profile and each separate review record. Requirement
coverage proves declared criterion/check mappings with current observed results; it does not claim
semantic completeness or implement arbitrary analysis assertions. Missing/unsupported evidence and
unresolved effects remain blocking.

Explicit operator export writes a bounded content-addressed delivery bundle into the existing
journal artifact store. The bundle contains a text diff, mappings, source/configuration/toolchain
identities and actual evidence with a verified/incomplete/unresolved status. It does not write the
target, merge, publish or deploy. BRC-028 qualifies the complete offline parser workflow with a
portable boundary defect and unchanged original targets.
[Contract](engine/supervision-and-completion.md)

**Where it stands:** BRC-026 and BRC-028 are verified.

### ADR-024: Proposal-only stream normalization, durable budgets and explicit context

**In plain words:** Provider output is normalized into proposals. The host keeps the routes and a
durable budget ledger. Context for a model is selected under an exact grant.

**Status:** No status word was written in this record. It was recorded with BRC-029, BRC-032 and
BRC-033.

BRC-029/032/033 use one normalized native transport contract. No partial stream or model tool call
owns execution authority. Explicit terminal events plus transport EOF govern publication; default
reconnect is disabled, parallel proposals remain data, and the single-worker bridge refuses silent
selection.

The host owns per-role routes, fallback restrictions and a dedicated durable request ledger. Persist
reservations before calls; preserve actual route and unknown usage/cost. Interrupted transports
retain charges and block further dispatch. Observed-token/cost information is delayed evidence, not
a guaranteed monetary cap.

Context is selected through an exact host grant and bound to candidate/configuration/task. Preserve
protected prompts, explicit provenance, required material and atomic attachment; optional truncation
remains visible. Instruction-shaped repository/tool content is untrusted data and cannot mint native
authority. Supervisor history hashes the actual augmented request. Credentials/data-egress, real
HTTP transports and live qualification remain separate prerequisites.
[Contract](engine/providers.md)

**Where it stands:** BRC-029, BRC-032 and BRC-033 are verified.

### ADR-025: Transport-owned credentials and explicit egress admission

**In plain words:** Credentials are private files read by the transport, and a provider is contacted
only at an endpoint the egress policy names.

**Status:** No status word was written in this record. It was recorded with BRC-034.

BRC-034 uses private descriptor-relative credential files rather than inherited environment
variables. Host-owned configuration binds one provider to an exact restricted HTTPS endpoint and a
symbolic secret reference. Offline/no-egress modes and unlisted providers fail before credential
resolution or connector dispatch. Preflight precedes standard budget-record route persistence;
network dispatch remains after durable reservation.

Credential-capable transports use Guarded around trusted native Connector implementations. Secrets
have no serialization/debug interface and enter authentication separately from model inputs. Buffer
and validate complete streams before release; withhold literal credential echoes and raw transport
diagnostics. Retain existing native child environment clearing and reviewed filesystem isolation.
This is a host-code trust boundary, not a sandbox for arbitrary Rust callbacks. Do not claim
HTTP/TLS qualification until BRC-030/031 implement and test actual clients. [Contract and
limits](engine/providers.md)

**Where it stands:** BRC-034 is verified.

### ADR-026: Native direct providers and bounded stateless continuations

**In plain words:** Anthropic and OpenAI are reached through one native HTTPS stack with strict
limits. A continuation is bound to the complete exchange.

**Status:** No status word was written in this record. It was recorded with BRC-030 and BRC-031.

BRC-030/031 use one locked native HTTPS stack with provider-specific SSE decoders. Keep public-root
TLS verification enabled, disable redirects/proxies/library retries, bound generated requests and
wire responses, and cancel owned async I/O before returning. Model IDs remain explicit host
configuration; accepted responses must match them. Advertise only Brainiac client functions whose
arguments contain native typed reply frames. Unknown/server tools cannot become local actions.

Extend the normalized v1 event schema additively with bounded opaque reasoning state, preserving
existing fixtures. Tool-result continuation is a non-deserializable native object tied to a new
request digest containing the complete exchange. Preserve opaque OpenAI reasoning items without
exposing readable reasoning. Validate the final HTTP payload against the credential after decoding
nested tool-result data.

Pin the direct transport configuration in the durable budget ledger before its first request.
Require revalidation on reopen and refuse adoption of prior unbound history. Keep one-generation CLI
calls separate from the two-request, no-action live smoke. Synthetic wire fixtures and local TLS are
implementation evidence; the task's explicit real-account smoke remains necessary before BRC-030/031
verification. [Contract and limitations](engine/providers.md).

**Where it stands:** BRC-030 and BRC-031 are implemented, not verified. The real-account smoke test
the record requires has not been run, so both tasks stay short of verified.

### ADR-027: One repository and one kit for C++ and Rust

**In plain words:** the engine and the kit are one product in one repository under one version
number, and the kit is one tree that serves C++ and Rust repositories alike.

**Status:** Accepted on 2026-12-13. Requirement: BR-24. Milestone: K1.

#### Context

Three bodies of work address the same problem, a model that writes code and cannot be taken at its
word, from two ends:

- The engine puts the model outside the repository and has deterministic code decide what is
  allowed and what counts as done.
- A kit for C++ repositories and a kit for Rust repositories shape how a coding agent behaves
  inside a repository: rules it reads, hooks that stop dangerous commands, skills, slash commands
  and agents.

Kept apart, they cost more than they should:

- **Every shared rule exists twice.** The two kits have the same settings, the same hook parser,
  the same billing guard and the same git, publishing and installing rules. They differ in the
  word "C++" or "Rust". A fix made in one copy has to be remembered in the other.
- **A repository with both languages has no correct kit.** Each kit's guard knows only its own
  build directories and its own package tools.
- **The rule about paid model usage is stated in two places that do not know each other.** The
  kits forbid an agent from starting paid model usage. The engine has two commands that call a
  provider.
- **The kits plan a command-line installer that does not exist**, and the engine has a skill
  format the kits' skills do not use.

Facts that limit the choice:

- A Claude Code plugin carries skills, slash commands, agents and hooks. It cannot carry rules,
  permission settings or a `CLAUDE.md`.
- The engine's verification records name source paths such as `src/journal.rs`.
- A skill has to be self-contained: the engine's package format rejects a path outside the
  package, and a plugin skill cannot read a sibling's files.
- The engine's skill selection admits at most 32,768 bytes of context in at most 16 items of at
  most 4,096 bytes each. A kit skill's main file is larger than one item.

#### Options

| Option | What it gives | What it costs |
|---|---|---|
| Integrated, in stages | One product: shared kit content written once, one gate, one documentation set; then the CLI installs the kit and the engine validates its skills. | The most work. |
| Side by side | The same layout and the same removal of duplicates, with the engine and the kit left independent. Faster and lower risk. | Two products in one repository; the kit installer stays unbuilt. |
| Kit first, engine reduced to an installer | The least engine to maintain. | Discards the verified engine, the part that cannot be recreated from instructions. Rejected before it was offered. |

The owner chose the first option on 2026-12-13.

#### Decision

**One product.** The name is Brainiac in text, paths, markers and the plugin name. The engine and
the kit live in one repository and are released together.

**One version.** The version is 0.5.0 for the engine and the kit. It is written in `Cargo.toml`
(and the matching entry of `Cargo.lock`), in `kit/.claude/.claude-plugin/plugin.json` and in
`kit/manifest.json`. `eng/check-kit.sh` fails when they differ.

**One gate.** `make check` runs the engine's checks and the kit's checks. Continuous integration
runs the whole gate on macOS and the kit half on Linux, because the hooks must work there and that
job needs no Rust toolchain.

**The engine stays a single crate at the repository root.** A Cargo workspace would change every
path the verification records name.

**One kit tree, `kit/.claude`, with two uses.** The same tree is what is copied into a
repository's `.claude/` and what Claude Code loads as a plugin. It is organised by who needs a
file:

| Owner | Content |
|---|---|
| `core` (every repository) | `settings.json`, the plugin manifest, the hooks and their shared helpers, the shared rules `00-brainiac`, `agents`, `git-workflow` and `hooks`, `brainiac/BRAINIAC.md`, the fix log, the decision records, and the `AGENTS.md` and `CLAUDE.md` templates. |
| `cpp` | `rules/cpp/`, `brainiac/cpp.md`, the C++ skills, the `cpp-*` slash commands and agents, and the C++ parts of the templates. |
| `rust` | `rules/rust/`, `brainiac/rust.md`, the Rust skills, the `rust-*` slash commands and agents, the Rust parts of the templates, and the hook helper that reads a crate's edition. |

`kit/manifest.json` lists every kit file with its owner. `eng/check-kit.sh` fails on a file that
is not listed and on a listed file that is missing. The rules for a language carry a `paths:`
header, so Claude Code loads them only when a file of that language is read or edited. Slash
commands and agents stay as mirrored pairs (`cpp-review` and `rust-review`, and so on), because
their procedures differ in substance; the structure check requires every `cpp-` file to have a
`rust-` twin.

**One plugin, named `brainiac`,** for both languages. It is a companion to the copied kit, not a
replacement for it. Because a plugin cannot ship rules or permission settings, the session-start
hook injects the shared safety rules when the kit runs as a plugin, and the Bash guard asks for
approval before a git command when the project has no copy of the kit. When the kit is also copied
into the project, the plugin's four helper hooks do nothing, so a file is formatted once and
context is injected once. The three guards run in both copies: a second block is harmless and a
missed block is not.

**One set of hooks, merged by one rule:**

> What a guard blocks is the union of both kits. What a guard lets through depends on the
> repository's language.

A block never depends on the repository: `cargo publish` is blocked in a C++ repository and
`make install` in a Rust one. An allowance never spreads: deleting `build`, `build-*`,
`cmake-build-*`, `out` or `.vs` is let through only in a repository detected as C++, and deleting
`target` only in one detected as Rust. A repository with both languages gets both sets. A
repository the guard cannot classify gets neither, and the delete becomes a question for the user.
The language comes from the kit's lock file when there is one, otherwise from `CMakeLists.txt` and
its relatives or `Cargo.toml` at the repository root. Every gated allowance has a test in a
repository of each kind.

**One rule about paid model usage,** stated once: an agent working in a repository never starts
paid model usage. The engine calls a provider only when the operator runs `brainiac provider live`
or `brainiac provider smoke` themselves, with a host-owned configuration and private credential
files outside the repository. The kit's billing guard blocks those two commands when an agent runs
them and leaves every other `provider` command alone.

**Duplicated reference files stay as declared copies.** Nine reference files exist in three C++
skills each. `eng/shared-copies.txt` declares each group, and the structure check fails when the
copies in a group differ.

**The work is tracked as its own milestone, K1,** beside the engine's milestones. K1 depends on no
engine milestone after M1, so its tasks can be verified while M3 is open.

#### Consequences

What becomes better:

- A shared rule, hook or setting is changed in one place and tested once.
- A repository with C++ and Rust is served correctly by one install.
- A safety rule cannot be lost in a later merge without a test failing: every hook case of both
  kits is in `eng/test-hooks.sh`, and the suite runs a second time without `jq`.
- The engine and the kit cannot be released at different versions by accident.

What it costs:

- The Bash guard holds the rules of two languages and a language detector, so it is longer and has
  more ways to be wrong. Its decision record (below) sets the standard for adding a rule.
- The plugin gives less than the copied kit: it does not load the language rules by itself. The
  documentation has to say which way of loading gives what; see [the plugin page](kit/plugin.md).
- One version number means a kit-only change moves the engine's version too.
- The nine shared reference files are 18 extra copies that a check, not the file system, keeps
  identical.

What this decision does not do:

| Not built | State | Backlog task |
|---|---|---|
| `brainiac kit list`, `init`, `adopt`, `upgrade` and `doctor`. Today the kit is installed by `bash eng/install-kit.sh`. | Planned, not built | BRC-075 |
| A `brainiac-skill/v1` manifest for each kit skill, so the engine validates and selects kit skills. | Planned, not built | BRC-076 |
| A provenance value for content adapted from another project. The engine accepts only `"reuse": "original"` today. | Planned, not built | BRC-077 |

The engine's selection limits stated in the context are unchanged by this record. Whether a kit
skill is split to fit them or the limits are raised is decided in BRC-076, and a change to the
limits needs a record of its own because it alters behaviour verified in M2. No engine milestone,
schema or command changes with this record.

#### Related decision kept with the kit

The Bash guard decides by the command word that would run, never by text that merely mentions a
command. That decision, the parser it requires, the full list of rules and the section "One guard
for two languages" are recorded in the kit's own decision record:
[`kit/.claude/knowledge/decisions/007-command-word-guard.md`](../kit/.claude/knowledge/decisions/007-command-word-guard.md).
It lives in the kit because it is installed with it. The hooks are specified for users in
[the hooks reference](kit/hooks.md).

**Where it stands:** BRC-074 (the consolidation) is verified. BRC-075, BRC-076 and BRC-077 are
planned.

### ADR-028: Daily commands and the kit inside the binary

**In plain words:** a person starts using Brainiac in a project with one short command,
`brainiac init`, and the kit it installs is carried inside the `brainiac` binary.

**Status:** Accepted on 2026-12-14. Requirement: BR-24. Milestone: K1 (part of BRC-075).

#### Context

After the consolidation (ADR-027) the CLI had 81 commands and all of them belong to the engine: each
takes explicit directories and prints JSON, which suits a program that drives a run and does not
suit a person who wants to start work in a repository. The kit could only be installed by a shell
script run from a checkout, with two required options. The help was one block of fifty usage
lines with no explanation, and a command given wrong arguments answered only
`Invalid arguments.`

The design for BRC-075 planned `brainiac kit init --kit DIR --project ROOT --lang …`: correct, and
still three things to type that the program can find out by itself.

#### Options

1. **Keep explicit options everywhere** (`--kit`, `--project`, `--lang` all required). Consistent
   with the engine commands; every use needs the path of a Brainiac checkout.
2. **Short commands that work in the current folder, with the kit embedded in the binary.** One
   command to start; the binary grows by the size of the kit (about 8 MB) and must be rebuilt to
   carry a changed kit.
3. **Short commands that find the kit through an environment variable or a recorded path.** No
   growth of the binary; breaks when the checkout moves, and adds a setting to explain.

#### Decision

Option 2.

- **Five daily commands**: `help`, `init`, `skills`, `skill show`, `doctor`. They print text for a
  person and a versioned JSON document with `--json` (`brainiac-kit-install/v1`,
  `brainiac-kit-skills/v1`, `brainiac-kit-skill/v1`, `brainiac-kit-doctor/v1`), and use the exit
  statuses of the engine commands: 0 done, 2 refused, 3 not healthy.
- **`init` and `doctor` default to the current folder**; `--project DIR` names another. This is
  the one place where a `brainiac` command reads the current folder. The engine commands keep
  their explicit roots.
- **`init` detects the language** from the same build files the kit's hooks look for, and is
  refused (`language_not_detected`) when there is none and none is named.
- **The kit is embedded at build time** by `build.rs`, which lists every file under `kit/`. The
  build script uses the standard library only, so the locked, offline build is unchanged.
- **`init` produces the tree `eng/install-kit.sh` produces.** A test installs with both and
  compares the trees for C++, Rust and both. The shell script stays for machines without the Rust
  toolchain.
- **`init` writes only inside the project**: it plans every write first, refuses a path that passes
  through a symbolic link (`unsafe_project_path`), and never replaces a file that differs.
- **Help is one table** (`src/help.rs`): the overview lists command words with one line each;
  `brainiac help COMMAND` prints every form with a sentence; wrong arguments for a known command
  print that command's forms. A test fails when a listed command has no help entry.
- **Colour marks the language**: C++ blue (256-colour 33), Rust orange (208). It is on only when
  standard output is a terminal, off when `NO_COLOR` is set, and never in JSON.

#### Consequences

- A kit change reaches users only through a new build of the binary; `cargo install` again after
  changing `kit/`.
- The binary is about 8 MB larger.
- `--skill` records the chosen skills in the lock file (`"skills": […]`), a field the hooks ignore.
- Not done here, and still BRC-075: replacing unchanged files on upgrade, adopting an old
  hand-copied kit, and per-file hashes in the lock. Until then a file that a newer kit changed is
  reported by `doctor` as "changed by you".
- The planned names `brainiac kit init` and `brainiac kit doctor` are replaced by `brainiac init`
  and `brainiac doctor`; BRC-075's text in `planning/tasks.json` still uses the old names.

### ADR-029: A pinned tool may be up to 1 GiB

**In plain words:** the engine records the SHA-256 digest of every build tool before it lets a
check run it, and it refused any tool file larger than 256 MiB. A real compiler is larger than
that, so the limit is now 1 GiB.

**Status:** Accepted on 2026-12-14. Requirement: BR-13. Milestone: M2.

#### Context

`brainiac toolchain inspect` and every check hash each tool of the toolchain profile, and refuse a
file that is not a regular file or is over a size limit with `unsupported_tool_file`. The limit
was 256 MiB. Every test had run on one Mac with macOS 27, where
`/Library/Developer/CommandLineTools/usr/bin/clang` holds one processor architecture and is
119 MiB.

The first CI run on GitHub's macOS runner failed all eight tests of `tests/m2_checks.rs`: there the
same path holds the compiler for two architectures (x86_64 and arm64) in one file of 290,664,032
bytes, 277 MiB. On such a Mac nobody could pin Apple's C or C++ compiler, so no C++ check could
run.

#### Options

1. **Keep 256 MiB and skip the native tests on CI.** The engine stays unusable for C++ on every
   Mac whose `clang` holds two architectures.
2. **Remove the limit.** A profile could then name a file of any size, and one check could spend
   unbounded time hashing.
3. **Raise the limit to 1 GiB.** Room for the largest compiler seen (277 MiB) more than three times
   over, and still a bound.

#### Decision

Option 3. The limit is one constant, `MAX_TOOL_BYTES` in `src/toolchain.rs`. The file is hashed as
a stream through a 64 KiB buffer, so the limit bounds time and not memory.

#### Consequences

- The error names and the profile's schema do not change; only the size that is refused does.
- Hashing 1 GiB takes about 2 seconds in a release build on the Mac this was measured on (277 MiB
  in 0.5 s).
- In debug and test builds the `sha2` crate is now compiled with optimisation
  (`[profile.dev.package.sha2]` in `Cargo.toml`). Without it SHA-256 ran at about 26 MiB/s, and
  the tests, which hash the real compilers at every check, spent most of their time hashing.
- Not changed: a command's own executable is still read whole into memory and limited to 128 MiB
  (`src/executor.rs`). A check launches `cargo`, `cmake` or `ctest`, which are far smaller; a
  profile that makes a two-architecture `clang` the direct executable of a check is refused with
  `executable_read_limit`.

## What can go wrong

Mistakes people make with decision records, and what to do instead:

| Mistake | Why it is a problem | What to do |
|---|---|---|
| Editing an old record so that it matches the code | The record stops being evidence of what was decided, and every reference to it becomes unreliable. | Write a new record that names the old one, and change only the old one's status line. |
| Reading `Proposed` as "ignore this" | Several proposed records describe what the code does. Breaking one changes behaviour that tests rely on. | Read "Where it stands", then the linked engine document. |
| Reading `Accepted` as "works everywhere" | Every acceptance was earned on one macOS host and within a stated scope. | Read the scope after the word, and the "does not" sentences. |
| Changing a contract without a record | A schema name, limit or exit code changes and nobody can say why or what else depended on it. | Write the record first; list the affected tasks, examples and stored formats. |
| Putting a hook decision here | It would not ship with the kit, where the people affected by it will look. | Put it in `kit/.claude/knowledge/decisions/` and link to it from here. |

The engine enforces its recorded contracts by refusing. One example of a contract from ADR-004 (a
Blueprint is `brainiac/v1`, and unknown versions are rejected) as the CLI reports it. The file is
a copy of `examples/blueprints/cpp-feature.json` with `apiVersion` changed to `brainiac/v2`:

```console
$ brainiac blueprint validate --file /tmp/demo/host/bad-version.json
{
  "column": 0,
  "error": "unsupported_version",
  "line": 0
}
$ echo $?
2
```

If you need the behaviour to change, the path is a new record and a new schema version, not an
edit to the check.

**Read next:** [architecture](architecture.md) for how the decisions fit together,
[requirements](requirements.md) for what they serve, and
[engineering standards](engine/engineering-standards.md) for the rules that keep contracts stable.
