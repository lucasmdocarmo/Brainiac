# Blueprint integration

BRC-007 implements the native JSON project manifest. The Rust parser and generated schema describe the structural contract. It accepts one bounded document, preserves array order and hashes canonical JSON. BRC-008 implements semantic workflow and plan validation. BRC-011 freezes the selected target and configuration. [Results and contract limits](../planning/records/BRC-008-011.md) Workflow/plan execution and AIDEN import remain proposed below. [Project schema](../schemas/project-blueprint-v1.json) · [Validation record](../planning/records/BRC-007-010.md)

Brainiac should use a native declarative JSON project manifest and separately versioned workflow/plan artifacts. JSON is the first and only native syntax in the baseline; a future TOML frontend would normalize to the same typed model and is not promised for v1. An AIDEN Blueprint may be inspected and translated into a constrained draft when explicit mappings exist. Neither imported data nor model-produced plans may grant authority to execute arbitrary code.

## Reference implementation and scope

The visible Blueprint implementation is split between `aiden-sdk` (contracts, validation, execution) and `aiden-studio` (authoring, publication). Discovery was bounded to the five supplied repositories; no separate Blueprint repository was identified. The importer targets a documented subset of the inspected `aiwh/v1` format, not every feature that might share that name.

| Observation in AIDEN | Evidence | Brainiac implication |
| --- | --- | --- |
| Blueprint identifies API version, kind, revision, target SDK and tenant; spec carries modules, capabilities, workflows, UI and connections | [schema.ts](../../../aiden-sdk/packages/aiden-blueprint/src/schema.ts#L80) | Give native project configuration its own schema/version; do not relabel an AIDEN customer document as an engineering manifest. |
| YAML parsing and shape validation precede semantic validation against actual catalogs | [validate.ts](../../../aiden-sdk/packages/aiden-blueprint/src/validate.ts#L139) | Parse, validate types, resolve references, then validate executable meaning and authority. |
| Workflow dependencies and child-workflow cycles are validated | [workflow.ts](../../../aiden-sdk/packages/aiden-kit/src/workflow.ts#L394) | Validate all graph edges, typed outputs and cycles before execution; model selection must stay inside validated eligible steps. |
| Input interpolation and boolean guards use a handwritten parser | [expression.ts](../../../aiden-sdk/packages/aiden-kit/src/expression.ts#L3) | Retain the data/code distinction, but use explicit typed references and fixed declarative predicates rather than importing expression strings. |
| Structural changes differ from hot field changes; unmapped paths default to structural | [tiers.ts](../../../aiden-sdk/packages/aiden-blueprint/src/tiers.ts#L170) | Classify every change, fail closed on unknown execution-impacting fields, and freeze execution-relevant configuration per run. |
| Policy severity is allow < approval < reject; the runtime adds Blueprint rules to a platform floor | [policy.ts](../../../aiden-sdk/packages/aiden-kit/src/policy.ts#L85), [instance.ts](../../../aiden-sdk/packages/aiden-runtime/src/instance.ts#L1092) | Additional project rules may restrict authority; they cannot widen a user/host limit. |
| Imported WorkHub proposals are inspected and applied through a validated edit, not applied automatically on import | [proposals.ts](../../../aiden-studio/src/server/projects/proposals.ts#L10) | Import is a reviewable conversion artifact; execution is a separate operation under current authorization. |

One important precision: AIDEN's generic policy engine defaults `gateIrreversibleEffects` to false ([policy.ts](../../../aiden-sdk/packages/aiden-kit/src/policy.ts#L129)). Higher-level executor behavior must be examined separately before claiming all irreversible operations are universally gated. Brainiac must define its own admission rules explicitly rather than inherit a README slogan.

## Proposed artifact model

```mermaid
flowchart LR
    User[User request and authority] --> Profile[Detected project profile]
    Manifest[Native project manifest] --> Validate[Shape and semantic validation]
    Profile --> Validate
    Import[AIDEN import report and draft] --> Manifest
    Validate --> Plan[Versioned engineering plan]
    Plan --> Run[Immutable run snapshot]
    User --> Ceiling[Host and user authority ceiling]
    Ceiling --> Run
    Run --> Executor[Native operation executor]
    Executor --> Evidence[Results and artifact provenance]
    Evidence --> Repair[Bounded repair or replanning]
    Repair --> Plan
```

| Artifact | Purpose | Required relationships |
| --- | --- | --- |
| Project manifest (`brainiac/v1`, JSON) | Stable project identity, language/build profile, selected tool/provider integrations, verification policy and requested authority restrictions | Schema version; declared root; source identity; profile/tool adapter versions; references to secrets, never secret values |
| Requirement/design documents | Human-readable intent, constraints, tradeoffs and acceptance criteria | Stable requirement IDs; source links; revision/content digests; explicit assumptions and unknowns |
| Workflow definition | Reusable sequence/graph of permitted engineering operations | Typed input/output contracts; dependencies; conditions; effect declarations; bounded retry policy |
| Concrete plan (`brainiac-plan/v1`) | Work selected for this request, including tasks, documentation/design, implementation, checks, optional PoCs and deployment | Requirement-to-task-to-evidence mapping; project/profile snapshot; exact workflow revision; completion criteria |
| Run snapshot | Immutable execution inputs | Manifest, plan, source tree, policy, adapter and toolchain identities; selected provider/model; authority grant reference; budgets |
| Result/evidence records | What actually happened | Attempt IDs; command/tool identity; source/artifact hashes; exit/outcome; timing; environment/workload metadata; artifact references |
| Import report | Explains AIDEN conversion coverage and unresolved mappings | Source bytes/digest; importer version; supported source schema; mapped fields; diagnostics; draft digest; no execution implied |

A repository commit is insufficient identity when the working tree is dirty. The run must also bind the content of relevant uncommitted and untracked inputs, without copying secrets or ignored bulk data indiscriminately. Exclusions are explicit and appear in evidence limits.

## Strict data semantics

1. Accept bounded JSON document size/depth and reject duplicate keys, unknown schema versions, invalid scalar types and unknown fields outside a defined non-executable extension namespace. Reject unresolved references and ambiguous defaults. The separate AIDEN import path may parse YAML; custom tags and uncontrolled alias expansion are forbidden there, and its output is native JSON rather than a second native parser contract.
2. Validate each operation against an installed, pinned adapter contract. A string called `build` does not identify an executable. Resolve an operation/profile ID to a trusted adapter that constructs a process argument vector. Shell substitution, inline script bodies, dynamic library paths, and arbitrary command templates are not native manifest features.
3. Represent dependencies and value references explicitly by step/output/field identifiers. No `${...}` evaluation, JavaScript, Python, Lua, shell fragments, or general-purpose expression language. Conditions are a bounded set of typed predicates over recorded outputs, with explicit handling of absent, null and failed results.
4. Validate graph acyclicity, unique IDs, input/output type compatibility, output existence, ordering restrictions and required evidence gates. Iteration belongs to an explicit bounded repair mechanism; it is not an unrestricted graph cycle.
5. Classify paths by owner before resolving them: source/patch paths are target-project-relative; workflow/configuration references are relative to their declaring file inside an authorized configuration bundle; state/artifact paths are supervisor-owned. Freeze the configuration bundle and verify each boundary independently, including traversal, symlinks and concurrent path changes. Do not use string-prefix checks as a containment proof. Separate patchable source paths from action-specific process-writable build/scratch roots; a build does not inherit patch authority.
6. Prompts, comments, repository files, compiler diagnostics, external documents and imported configuration remain task data. They may inform a plan but cannot replace host policy or grant tool authority.

For C++ and Rust, a build manifest or build script can itself execute code. A trusted `cmake`/`cargo` adapter and argument vector do not make the target project safe. Builds, tests, benchmarks and profilers must run inside the same enforceable authority and resource boundary as other commands.

## Authority and autonomy

The effective permission is the intersection of **host limits, the user's authorized scope, project restrictions, run restrictions, and the selected tool's declared effects**. Budgets use the most restrictive applicable bound. An imported `allow` or model-selected operation cannot cancel a denial at a higher boundary.

Permission dimensions include file read/write roots, process execution, network destinations, secret references, installation, repository publication, deployment targets and resource budgets. There is no single `autonomous: true` switch that overrides those dimensions.

Routine authorized engineering work proceeds without repeated confirmation: inspect, plan, patch, compile, test, repair and gather evidence within the granted envelope. A change that exceeds the envelope is reported with the exact requested effect and prepared artifact. Unknown authority blocks that effect; it does not retroactively authorize it. Existing user authorization must not be discarded merely because a workflow step carries a generic approval label.

A proposal and its approval bind the operation, inputs, target identity, artifact digest, policy version and expiry/revocation state. Revalidate those bindings before execution. Changed source, artifact or deployment target invalidates the relevant approval. A role name imported from AIDEN is descriptive metadata until a trusted identity mapping is configured.

## Versioning and change handling

Every accepted manifest/plan revision has a canonical content digest and an explicitly versioned digest scheme. Preserve array order where order is meaningful; sorting every array as a set would erase workflow semantics. Hashes detect mismatches, not trust: signatures or an explicitly trusted release source are separate concerns.

Pin the schema, Brainiac runner, operation adapters/plugins, toolchain/profile, provider configuration and model identifier at run creation. Record resolved tool executable identity and version, not only a friendly command name. Mutable provider aliases must be labeled as such; recording the alias does not pin undisclosed server-side weights.

Execution-relevant changes create a new revision and checkpoint/replan boundary. This includes compiler flags, test requirements, benchmark workloads, provider routes, paths, credentials' reference names, budgets, dependency locks, permission requests and deployment targets. Display-only labels may refresh without changing an existing run. Brainiac should not initially copy AIDEN's hot-update treatment of workflow inputs/gates: stable engineering evidence requires a stable run snapshot.

Resume compares the checkpoint with the current source, toolchain, authority and plan. Mismatches invalidate affected evidence and create a revised plan or an explicit blocked result. Revocation applies immediately; freezing a snapshot must not freeze a revoked permission. A changed file does not necessarily invalidate all earlier discovery, but the dependency relationship must justify each reused result.

## Constrained AIDEN import

Import is optional and separate from Brainiac's native project operation. The first importer is an inspect/translate workflow with no side effects on the source Blueprint or target project beyond an explicitly selected draft/report destination.

| AIDEN element | Proposed treatment |
| --- | --- |
| `apiVersion`, kind, metadata/revision/SDK | Validate supported version; preserve source provenance. Do not reuse the AIDEN SDK number as Brainiac's schema version. |
| Capability/module IDs | Require an explicit mapping to an installed Brainiac operation contract and compatible effects. Never infer execution from a similarly named tool. |
| Workflow objectives/steps | Preserve objective text as intent; translate only mapped steps with equivalent typed dependencies. Unmapped required steps make the workflow non-executable. |
| `${steps...}` references | Translate only a supported whole-value reference into a typed output reference. Mixed string interpolation or arbitrary source expressions receive diagnostics. Never execute the original text. |
| Boolean `when` guards | Translate only a documented subset with exact type/missing-value semantics into fixed predicates. Otherwise report unsupported condition. |
| Deterministic-step restrictions | Preserve ordering constraints when the native graph can represent them; reject any conversion that relaxes them. |
| Policy, gates and role names | Preserve source intent and limitations in the report; translate only when effects and trusted identities have explicit equivalents. Native authority ceiling always applies. |
| AI adapter settings | Produce a provider configuration proposal only if supported; resolve model/API capabilities and secret references independently. Do not reuse provider secrets or assume compatible transport semantics. |
| Files, HTTP and other infrastructure adapters | Map to approved native integrations by registered adapter contract, not by source-provided executable/path. |
| RFQ, quotes, suppliers, awards, spend | Unmapped business capabilities by default. A spend threshold is not automatically a model-token budget or deployment permission. |
| Customer tenancy, portal grants and business roles | Preserve as provenance; do not convert into local filesystem or cloud authority. |
| UI pages/widgets, notifications and business presentation | Retain in the report as unsupported/non-execution metadata. Never silently claim these surfaces were reproduced. |
| Schedules and event triggers | Report disabled/unsupported unless a separately authorized native trigger integration exists. Import must not start unattended future runs. |

Diagnostics should include a stable code, source path, severity, explanation, affected workflow, and required mapping. Candidate categories are unsupported source version, unmapped capability, effect mismatch, unsupported expression, unresolved output, identity mapping required, unsupported presentation, and authority escalation. Exact identifiers belong to the eventual schema catalog.

The report distinguishes **fully mapped draft**, **partial draft with blockers**, and **rejected input**. “Fully mapped” means conversion passed the supported-subset checks; it does not mean code ran, business outcomes are equivalent, or the artifact is approved. Dropping an unmappable required capability is never a successful import. There is no general round-trip or full `aiwh/v1` compatibility promise.

## Verification required before implementation is called complete

| Test family | Required evidence |
| --- | --- |
| Parser | Duplicate/unknown keys, over-limit inputs, malformed types, custom YAML tags/aliases and schema-version rejection |
| References/graph | Cycles, duplicate task IDs, missing outputs, wrong types, skipped required gates, absent-value condition semantics |
| Authority | Project/import/model attempts to widen filesystem/network/deploy scope; revoked grants; changed approval inputs |
| Identity | Canonical digest stability; order-sensitive arrays; dirty-tree changes; executable/plugin/toolchain mismatch on resume |
| Import | Supported fixture maps exactly; business capability reports blocker; unsupported guards cannot execute; original bytes remain unchanged |
| Execution evidence | A changed source/artifact invalidates stale build/test results; not-run/unavailable never becomes passed; model narrative cannot satisfy a verifier |
| Recovery | Crash before/after journal writes, patch application, external request and deployment receipt; reconciliation prevents unsupported exactly-once claims |

Successful parsing and offline fixture tests establish only those boundaries. End-to-end C++/Rust workflows, real provider conformance, OS isolation and deployment adapters need their own acceptance evidence in the main implementation plan.
