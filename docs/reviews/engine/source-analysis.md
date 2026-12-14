# Source analysis for Brainiac

Status: planning evidence, 2026-10-29. No Brainiac runtime is implemented by this document.

Brainiac is a proposed native CLI engineering framework for C++ and Rust projects. The useful inheritance from these sources is a governed execution model, provider interfaces, structured artifacts, verification procedures, and an autonomous engineering loop. It is not a translation of their procurement application, web framework, or data platform.

## Evidence boundary

**Observed** means read in the local source snapshot. **Proposed** means a Brainiac design choice. **Unknown** means not established by this inspection. Source links are relative to this document and resolve to the five sibling source directories in the current workspace; they are not vendored dependencies or immutable upstream permalinks. Line anchors identify the inspected snapshot and may drift.

This investigation used ordinary source inspection as directed by the reverse-engineer-anything workflow. No binary decompiler, provider setup, application startup, dependency installation, live model call, deployment, or source-repository mutation was required. Existing tests were inspected selectively; their presence is not a fresh passing test result. This is architectural discovery, not a complete security or correctness audit.

The bounded discovery found Blueprint authoring in `aiden-studio` and Blueprint contracts/runtime in `aiden-sdk`. It did not identify a separate repository named Blueprint among the five supplied directories. This integration plan uses those two implementations as the reference; it does not claim that no other Blueprint project exists elsewhere.

## Five repositories, five different responsibilities

| Repository | Observed responsibility | Relevant source |
| --- | --- | --- |
| `aiden-sdk-cli` | Reusable TypeScript application packages, a template-copy CLI, upgrades/codemods, and a provider-neutral AI client contract | [init implementation](../../../aiden-sdk-cli/packages/aiden-cli/src/commands/init.ts#L77), [AI client types](../../../aiden-sdk-cli/packages/aiden-ai/src/client.ts#L20) |
| `aiden-sdk` | Blueprint-configured capability registry and governed execution runtime; policy, proposals, workflows, infrastructure ports, and domain catalogs | [instance composition](../../../aiden-sdk/packages/aiden-runtime/src/instance.ts#L781), [canonical image](../../../aiden-sdk/packages/aiden-runtime/src/image.ts#L145) |
| `aiden-studio` | Web control plane for authoring, validating, publishing, and deploying Blueprint configurations against an existing image | [wizard](../../../aiden-studio/src/components/wizard/blueprint-wizard.tsx#L61), [prepare Blueprint](../../../aiden-studio/src/server/projects/service.ts#L196), [provision](../../../aiden-studio/src/server/platform/blueprint-ops.ts#L65) |
| `ai-workhub` | Domain application with constrained reasoning agents, persona-scoped data retrieval, and structured business artifacts | [agent harness](../../../ai-workhub/src/lib/agents/harness.ts#L255), [artifact emission](../../../ai-workhub/src/lib/agents/emit-tools.ts#L55) |
| `maiven` | Governed analytical data platform, plus a separate engineering executor that runs an agent against repository/product tools | [gateway](../../../maiven/gateway/app/main.py#L1), [metric contract](../../../maiven/gateway/app/metric_layer.py#L287), [engineering run](../../../maiven/executor/src/run.ts#L33) |

The two CLIs named `aiden` serve different responsibilities. The toolkit CLI initializes/upgrades applications. The platform CLI inspects catalogs, validates Blueprints, and provisions instances. Brainiac must give its own commands unambiguous responsibilities instead of merging these meanings implicitly.

## What actually executes

```mermaid
flowchart TD
    Toolkit[Toolkit CLI: template and package composition] --> App[Generated application foundation]
    Studio[Studio: operator-authored Blueprint] --> Platform[Platform CLI: validate and provision]
    Platform --> Runtime[AIDEN: executor and workflow runner]
    Runtime --> Business[Domain capabilities and infrastructure ports]
    WorkHub[WorkHub reasoning harness] --> Reads[Governed MAIVEN reads]
    WorkHub --> Artifact[Schema-validated business artifact]
    Ticket[MAIVEN engineering ticket] --> Agent[Claude Agent SDK loop]
    Agent --> Tools[Files, shell, and configured MCP tools]
    Agent --> Events[Persisted events and streamed progress]
```

### AIDEN runtime: configuration selects existing implementations

`createInstance` composes the fixed image, computes its identity, checks the expected image/version, creates the registry, validates the Blueprint, derives module entitlements, and resolves adapters ([instance.ts, lines 807–870](../../../aiden-sdk/packages/aiden-runtime/src/instance.ts#L807)). All capabilities ship; enabled capabilities and entitlements determine reachability.

The platform policy floor is combined with Blueprint additions before creating the executor. The executor is then passed to the workflow runner; both are passed to the scheduler ([instance.ts, lines 1092–1205](../../../aiden-sdk/packages/aiden-runtime/src/instance.ts#L1092), [scheduler assembly](../../../aiden-sdk/packages/aiden-runtime/src/instance.ts#L1338)). The host is responsible for ticking the scheduler. Code organization alone does not prove transactional external effects or complete authorization coverage.

The image identity is a hash of a declared projection, not a proof of identical executable bytes. Capability schemas are excluded, implementation bodies contribute their presence, and adapter factories contribute names/required-secret declarations ([schema exclusion](../../../aiden-sdk/packages/aiden-runtime/src/image.ts#L216), [body presence](../../../aiden-sdk/packages/aiden-runtime/src/image.ts#L277), [adapter projection](../../../aiden-sdk/packages/aiden-runtime/src/image.ts#L338)). An external `artifactId` is separate ([image.ts](../../../aiden-sdk/packages/aiden-runtime/src/image.ts#L429)). Brainiac must bind actual runner/tool/plugin artifacts as well as configuration.

The RFQ example intentionally substitutes deterministic offline AI and memory infrastructure ([rfq-e2e.ts](../../../aiden-sdk/examples/rfq-e2e.ts#L251)). Its live-mode example is not proof of durable storage, provider availability, or production safety.

### Studio: current source is configuration authoring

The current flow is wizard draft → Blueprint document/YAML → platform CLI validation → revision/deployment spec → deployer. Its CLI boundary uses `execFile` with an argument vector and checks the output envelope scheme ([cli.ts](../../../aiden-studio/src/server/platform/cli.ts#L45)). File writes in this path preserve configuration and proposal documents; they do not generate customer application source.

The deployer receives a spec, Blueprint, operator env-file path, and optional image selection ([deploy.ts](../../../aiden-studio/src/server/platform/deploy.ts#L101)). Publishing a spec can succeed while readiness still reports missing secrets; published, deployed, and ready are different facts ([blueprint-ops.ts](../../../aiden-studio/src/server/platform/blueprint-ops.ts#L59)).

An AI-client factory exists at [src/lib/ai.ts](../../../aiden-studio/src/lib/ai.ts#L17). A bounded search of current `src` found no consumers of that factory and no active requirement-to-code planner/worker. Historical tasks discuss a Claude-driven scaffold worker; that referenced worker is absent from the inspected source tree. Current [CLAUDE.md](../../../aiden-studio/CLAUDE.md#L3) explicitly describes the replacement with Blueprint authoring. Historical task completion prose must not be reported as a currently wired feature.

### Toolkit: scaffolding and provider normalization

The toolkit's `init` checks for an existing destination and configures a copied starter ([init.ts](../../../aiden-sdk-cli/packages/aiden-cli/src/commands/init.ts#L77)). This is a project bootstrap mechanism, not evidence of an autonomous compiler/test/repair loop.

The AI contract carries messages, tool definitions, returned tool calls, usage, structured output, streaming and cancellation ([client.ts](../../../aiden-sdk-cli/packages/aiden-ai/src/client.ts#L9)). This is useful interface vocabulary. A uniform interface does not establish equal provider semantics, reliable cancellation, exact billing, or compatibility with a particular current API/model version. Brainiac's Claude and GPT integrations need their own verified adapter contracts and conformance tests.

The starter also carries a human/assistant procedure for producing a PRD and tasks ([create-prd-tasks.md](../../../aiden-sdk-cli/templates/starter/.claude/commands/create-prd-tasks.md#L1)). This is useful workflow guidance, but a Markdown instruction is not a runtime-enforced dependency graph or verifier.

### WorkHub: constrained reasoning and structured results

The harness builds an exact tool set, installs per-call policy and audit hooks, uses strict MCP configuration, disallows shell/file mutation tools, bounds turns, and requires a structured artifact ([harness.ts](../../../ai-workhub/src/lib/agents/harness.ts#L255)). Emitted payloads are parsed against schemas ([emit-tools.ts](../../../ai-workhub/src/lib/agents/emit-tools.ts#L55)).

Its retrieval-based grounding check establishes that a retrieval happened when sourced facts are claimed. It does not prove each claim follows from a particular retrieved passage. Brainiac should retain source-to-claim links, compiler/test evidence, and uncertainty rather than promoting a retrieval event into proof.

The application also uses a conditional database update to claim an autopilot driver lease ([autopilot.ts](../../../ai-workhub/src/lib/rfx/autopilot.ts#L227)). Brainiac can adapt that single-owner principle for run/workspace mutation. A lease alone does not prove exactly-once effects or safe recovery after its owner stops heartbeating.

### MAIVEN: the closest source to an engineering agent

MAIVEN's ticket executor constructs prompts, selects MCP servers, and iterates the Claude Agent SDK stream. Estimate mode is read-oriented and limited to four turns; execution mode permits file/shell/MCP operations and uses a larger turn bound ([run.ts](../../../maiven/executor/src/run.ts#L33)). The server records run events and streams progress ([server.ts](../../../maiven/executor/src/server.ts#L71)).

This is the closest observed mechanism to Brainiac's intended engineering loop. Its particular permission policy is not an adequate native isolation design: execution uses `bypassPermissions` and a broad Bash allowance with a finite denylist ([permissions.ts](../../../maiven/executor/src/permissions.ts#L1)). Such strings are not proof of filesystem, network, process-tree, or credential containment. The cost ceiling is explicitly best-effort because cost becomes observable in result messages ([run.ts](../../../maiven/executor/src/run.ts#L10)); Brainiac must distinguish budget admission from final usage reconciliation.

The data gateway offers a separate lesson: expose typed, bounded operations whose authorization is enforced at the data boundary, rather than relying on a prompt or caller-selected persona ([metric_layer.py](../../../maiven/gateway/app/metric_layer.py#L287)). Brainiac can apply this to repository reads, patches, build tools, artifact stores, and deployment targets without requiring a warehouse.

## Adopt, adapt, reject

“Reject” here means exclude from Brainiac's design, not a judgment that the source feature is inappropriate for its original product.

| Source | Adopt | Adapt for Brainiac | Reject as a default |
| --- | --- | --- | --- |
| Toolkit | Versioned interfaces; provider adapters; explicit bootstrap/upgrade operations | C++/Rust project discovery and optional minimal templates; native process/API adapters | Mandatory Next.js/Prisma/UI stack; template copying described as autonomous engineering |
| Runtime SDK | Declared operations; deterministic policy evaluation; persistent proposals/results; workflow dependencies | Engineering actions, compiler/test contracts, patch preconditions, crash recovery and artifact evidence | RFQ modules as a universal domain; metadata hash as binary identity; unqualified replay claims |
| Studio | Catalog-driven configuration; validation before publication; inspectable revisions | CLI plan/manifest review, machine-readable diagnostics, execution summaries | Required web wizard; configuration changes presented as compiled product development; legacy workers treated as active |
| WorkHub | Exact tool sets; schema-validated output; provenance and usage capture | Planner/reviewer outputs with requirement IDs and evidence links; controlled writes through the executor | Business-specific prompts/artifact schemas; retrieval occurrence treated as factual proof; blanket no-write rule for the engineering executor |
| MAIVEN | Ticket/run lifecycle; streamed events; procedure-specific verification; typed data access | Autonomous discover/plan/edit/build/test/repair/profile/deploy stages with target-project adapters | Broad shell access plus denylist as containment; entire warehouse stack as a core dependency; provider-terminal cost checks called hard prepaid limits |

The common rule becomes: **the model chooses proposed work; the native executor checks and performs authorized operations; evidence determines whether the task is complete.** Autonomous operation means continued execution within an established authority envelope. It does not mean inventing broader permissions or marking unverified work successful.

## Guarantees Brainiac must establish independently

| Desired property | Missing evidence / required design work |
| --- | --- |
| Project alignment | Discover target build/test/deploy conventions and user constraints; pin that profile into the plan. Do not force CMake onto a different C++ build or a web template onto a Rust library. |
| Isolation | Specify OS-supported file/network/process controls, child-process termination, sandbox failures and unavailable-platform behavior. A tool registry is not an OS sandbox. |
| Patch correctness | Bind patches to base content hashes, detect concurrent edits, constrain paths/symlinks, apply atomically where possible, and preserve user changes. |
| Durable recovery | Define journal ordering, transaction boundaries, leases, interrupted external operations, and reconciliation. Do not blindly repeat a deployment after a crash. |
| Verification | Bind each check to source/artifact/toolchain hashes; distinguish passed, failed, unavailable, cancelled and not-run. Model text is not a test result. |
| Benchmarks/profiling | Preserve workload, hardware/OS/compiler/build settings, samples, baseline and raw artifacts; label unsupported generalizations. Profiling permission and available tools differ by OS. |
| Provider equivalence | Test Claude/GPT tool schemas, streaming, refusal, retry, timeout, usage, context handling and cancellation separately. A fallback must be authorized and recorded. |
| Budget control | Reserve before issuing work, bound tokens/time/process resources where supported, reconcile actual usage, and represent unknown provider charges honestly. |
| Deploy correctness | Select an explicit target adapter, validate prerequisites, bind artifact identity, record authorization, verify health, and document rollback/reconciliation limitations. |
| Reproducibility | Separate offline event reconstruction from fresh command execution and fresh model generation. None implies bit-identical behavior across machines. |

## Discovery result

Answered: repository responsibilities, major data/action paths, useful architectural patterns, and the Blueprint integration boundary. Partially answered: enforcement depth and recovery behavior across all subsystems; this pass identifies requirements, not a complete proof. Unresolved: live deployment behavior, provider availability, current test results, and full cross-platform native support. The Brainiac plan proposes a Rust core under ADR-001, with C++20 and Rust target projects treated equally and existing project toolchains preserved. That choice remains subject to the planned engineering spike; source inspection alone does not establish it as superior. The main planning documents own implementation choices and sequencing.
