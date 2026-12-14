# Continue work — Brainiac

Handoff prepared **2026-11-12**, using the America/Sao_Paulo client date. Last complete implementation validation: **2026-11-07**. This file is a restart guide for a future development session; it does not authorize or record a live API call, deployment, commit or push.

## 1. Resume here

**Brainiac has a verified offline engineering loop for C++ and Rust. Native GPT and Claude adapters are implemented and locally tested. Their real-account acceptance has not run.**

The next work is to finish BRC-030 and BRC-031 live acceptance, then qualify full live feature workflows in BRC-035. After M3 closes, implement configurable roles in BRC-036 and architecture/documentation workflows in BRC-037.

```text
NOW: M0 + M1 + M2 verified; M3 in progress
                     |
         BRC-030 GPT live acceptance
         BRC-031 Claude live acceptance
                     |
         BRC-035 full live C++/Rust loops
                     |
                 Close M3
                     |
         BRC-036 configurable agent roles
                     |
         BRC-037 architecture/documentation
                     |
         Remaining M4 → M5 → M6 → M7
```

The first two tasks already have code. Their remaining work is real-account qualification and any corrections that qualification exposes. Synthetic fixtures and local TLS tests cannot substitute for those acceptance checks. There is no verified one-command live feature-to-delivery experience yet.

### Source of truth and reading order

1. [AGENTS.md](AGENTS.md): repository rules and implementation boundaries.
2. [README.md](README.md): current capabilities and CLI entry points.
3. [Authoritative backlog](planning/tasks.json): statuses, stable action IDs, dependencies and acceptance.
4. [Execution order](planning/EXECUTION_ORDER.md) and [development plan](docs/EXECUTION_PLAN.md): milestone gates and dependency-valid waves.
5. [Latest adapter record](planning/records/BRC-030-031.md), [direct-provider contract](docs/DIRECT_PROVIDERS.md), [credential/egress contract](docs/PROVIDER_SECURITY.md) and [provider runtime](docs/PROVIDER_RUNTIME.md).
6. [M2 acceptance](planning/records/M2-CLOSEOUT.md) and [full offline loop evidence](planning/records/BRC-026-028.md).
7. [Architecture](docs/ARCHITECTURE.md), [decisions](docs/DECISIONS.md), [skills and agents](docs/SKILLS_AND_AGENTS.md), and the specific task's contracts/tests before editing it.

This handoff is a dated snapshot. If files changed after it, reconcile against the backlog and evidence records before selecting work. Do not use this document to overwrite newer decisions or user changes.

## 2. Product objective and boundaries

Deliver one native CLI and reusable Rust library that accepts an engineering feature/task for a C++ or Rust project and coordinates specification, planning, implementation, checks, repair, review and delivery. Later milestones add architecture/design, PoCs, performance measurements, integrations and deployment aligned with the client's stack.

- Core/CLI: Rust 2024, currently pinned to Rust 1.96.0. Package brainiac; library brainiac_core.
- Target projects: C++ and Rust. Existing C++ standard, Rust edition/MSRV/toolchain, build/test framework, CI and infrastructure are inputs to preserve.
- No React, TypeScript, Node.js or Python product-runtime requirement.
- Model providers propose typed operations. Deterministic host code owns permissions, effects and completion decisions.
- Brainiac's checkout, client checkout, captured source, writable run workspace, evidence store, provider ledger and credential vault are distinct boundaries.
- AIDEN source repositories are read-only design references, not runtime dependencies or source to copy wholesale. Native Blueprints already work; AIDEN Blueprint import is still BRC-060.
- Claude/GPT direct APIs are separate from optional Claude Code/Codex delegation. Delegated backends remain BRC-058; MCP remains BRC-059.
- Local export is a patch/evidence artifact. It is not a Git merge, remote publication or deployment.

## 3. Current completion state

There are **73 tasks and 148 stable actions**, mapped to **23 requirements** and **40 execution waves**. **37 tasks are verified, two implemented, and 34 planned: 36 unfinished tasks.** Task counts are not estimates of remaining time or effort.

| Milestone | Current state | Verified | Implemented, not verified | Planned | Outcome |
|---|---|---:|---:|---:|---|
| M0 — Foundation | Closed | 8 | 0 | 0 | Native core, contracts, process/storage feasibility and initial checks |
| M1 — Controlled local actions | Closed | 11 | 0 | 0 | Blueprint validation, snapshots, authority, workspaces, journals, patches and commands |
| M2 — Offline engineering loop | Closed | 14 | 0 | 0 | Specifications/plans/skills, real builds/tests, repair, review, recovery and export |
| M3 — Live providers | In progress | 4 | 2 | 1 | Provider foundation verified; direct adapters await live acceptance |
| M4 — Engineering workflows | Planned | 0 | 0 | 9 | Configurable roles, broader skills, design, documentation and collaboration |
| M5 — Performance | Planned | 0 | 0 | 6 | Workloads, benchmarking, profiling and evidence-driven optimization |
| M6 — Integrations/deployment | Planned | 0 | 0 | 8 | Client services/CI/infra, releases, deployment and recovery |
| M7 — Distribution/hardening | Planned | 0 | 0 | 10 | Host integrations, packaging, adversarial testing and beta qualification |

### What works now

| Capability | Current behavior | Evidence boundary |
|---|---|---|
| Project intake | Inspect an explicitly selected Git worktree; validate native Blueprint structure and semantics; freeze source and configuration | Does not infer a client from an ancestor repository |
| Specifications/plans | Validate requirements, acceptance mappings and dependency graphs; preserve revisions and invalidate downstream evidence | Current complete demonstrations use scripted reasoning |
| Skills | Validate packages; select and freeze content/provenance; bind bounded reasoning context | Five initial packages: decomposition, test-design, review, cpp and rust; behavioral breadth remains later work |
| Local execution | Apply revision-bound patches and run permitted commands in controlled workspaces | Reviewed cooperating macOS toolchains; not an arbitrary hostile-code sandbox |
| Native checks | Real Cargo and CMake/CTest execution with output/evidence capture | Declared coverage does not prove that tests are semantically adequate |
| Workflow control | Single-worker supervision, bounded repair, separate review, current-evidence completion gates | Role labels/model claims cannot create approval or successful evidence |
| Recovery | Persist intent/results, enforce ownership, cancellation/deadlines and unknown-outcome reconciliation | Uncertain external effects are not automatically replayed |
| Delivery | Immutable patch/evidence export preserving original targets | No automatic commit, merge, push or deployment |
| Provider infrastructure | Streams, routes, budgets, context, private-file credentials and explicit data-egress policy | Observed usage may be unavailable; cost is not invented |
| Direct providers | Native HTTPS, bounded SSE, typed calls, opaque reasoning continuation, offline replay and live/smoke CLI commands | Local tests pass; real-account and full-loop acceptance remain pending |

```text
Feature request
  → inspect + snapshot
  → specification + dependency plan + selected skills
  → typed proposal
  → policy/authority check
  → controlled patch/build/test
  → bounded repair if needed
  → separate review of the exact candidate
  → deterministic completion gate
  → immutable patch + evidence bundle
```

In the verified offline scenarios, reasoning responses are predetermined. Compilation, test failures, patch application, repairs, review gates, recovery and export are exercised with real local tools. This proves workflow control; it does not establish live model intelligence or quality.

### Validation baseline

The last complete make check passed formatting, warnings-denied all-target Clippy, locked offline all-target build, **17 unit tests, 152 integration tests, two compile-fail doctests**, and storage recovery/corruption checks. Nine ignored child entrypoints are deliberately invoked by parent tests. Both complete C++/Rust feature-loop scenarios passed.

Qualified host in that record: macOS 27.0.1 arm64; rustc 1.96.0 (ac68faa20 2026-05-25). Other hosts are not qualified by that result. GitHub CI results are not established by local success.

Executable-input fingerprint: `838826149ba44048ba8d85bc4bceea895c19c26bf9413dfc4f65ae9e73922136` over **214 files**, recomputed unchanged when this handoff was prepared. Convention: sort relative UTF-8 path bytes; hash each relative path, NUL, then the file's binary SHA-256. Inputs: Cargo.toml, Cargo.lock, Makefile, rust-toolchain.toml, schemas/*.json, non-Markdown src/examples/tests files, and Markdown under examples/skills. This is not a full-repository hash; documentation and planning changes are outside it.

The handoff is documentation-only. The full suite was not rerun on 2026-11-12. Historical temporary logs are referenced in the execution record under /private/tmp/brainiac-brc030-031-*.log. They may disappear and do not travel with a Git clone; regenerate evidence rather than assuming those paths exist elsewhere.

## 4. Repository and GitHub handoff

At handoff preparation, the actual Git root is the nested **brainiac/Brainiac** directory, originally at /Users/lucasmariano/Documents/AIDEN/brainiac/Brainiac. The outer AIDEN directory contains reference repositories; do not stage or push it as Brainiac.

The current base commit is `f2557d2529c581d0789cd1c6c0cd18021ccf3ee6` (Initial commit). **Only .gitattributes was tracked before this handoff. The implementation, tests, documentation, Cargo files and CI are untracked.** Pushing the current commit without adding and committing the intended repository files will not deliver the implementation.

The user will perform the GitHub push. This task does not create a commit, alter remotes or push anything. Before a future push, inspect the actual staged diff and file list from this Git root. Include the source, tests, schemas, examples, native skills, Cargo.lock, toolchain pin, Makefile, .github workflow, planning/evidence records, docs, AGENTS.md, .gitignore and this file. Keep client repositories and neighboring AIDEN sources outside the change.

.gitignore already excludes target/build output, selected .brainiac state/workspace/cache/credential directories, root .env files, profile data, core files and .DS_Store. These patterns do not protect arbitrary private files placed elsewhere: real host configuration, keys and live ledgers belong outside this repository.

A bounded scan of the 287 eligible files before this handoff found no private-key/key/database/env filename candidates. Credential-signature matches were inspected at seven locations in test sources: deliberately synthetic token text or private-key markers used to test rejection. No real credential was identified. The scan used selected signatures, ignored Git-excluded files, and limited individual files to 2 MB; it is not a comprehensive secret audit or a scan of Git history. Do not remove the negative fixtures just to silence a scanner; inspect and document them.

CI is [Native checks](.github/workflows/native.yml): macos-latest, 15-minute timeout, read-only contents permission, checkout without persisted credentials, rustc identity, cargo fetch --locked, then make check. This describes checked-in configuration, not a successful remote run. The remote runner's toolchain/native tools/isolation behavior still require observation.

## 5. First session after cloning or returning

1. Confirm the Git root and current branch; inspect local modifications. Preserve work that appeared after this handoff.
2. Read the files in section 1 and compare current task statuses with this snapshot.
3. Confirm the pinned Rust toolchain plus Git, C++ compiler, CMake and CTest required by native fixtures. Follow existing fixture/toolchain discovery; do not silently change project settings to accommodate missing tools.
4. Populate the locked dependency cache if necessary; then run the standard checks. Network dependency retrieval is distinct from model API access.
5. Review failures with their logs. If an outer automation sandbox prevents Brainiac's own macOS sandbox from initializing, use the host's normal approval mechanism to run the same checks outside that outer sandbox. Keep Brainiac's isolation profile enabled.
6. Establish the explicit host inputs in section 6 before live calls. No credential discovery or global configuration edits.
7. Execute the next dependency-ready task, record evidence, then synchronize the backlog and rendered views.

From the Brainiac repository root, these are existing commands:

```sh
git rev-parse --show-toplevel
git status --short
rustc --version --verbose
cargo fetch --locked
make check
```

For offline transport inspection after building:

```sh
./target/debug/brainiac provider http-schema
./target/debug/brainiac provider live-schema
./target/debug/brainiac provider egress-schema
./target/debug/brainiac provider wire-replay   --file examples/providers/wire/openai-tools.sse   --request examples/providers/request.json   --route examples/providers/openai-route.json   --config examples/providers/http-options.json
./target/debug/brainiac provider wire-replay   --file examples/providers/wire/anthropic-tools.sse   --request examples/providers/request.json   --route examples/providers/anthropic-route.json   --config examples/providers/http-options.json
```

The wire fixtures are authored synthetic contract samples, not live captures. They need no provider account. These commands validate transport behavior and do not execute proposed project actions.

Focused checks for provider changes:

```sh
cargo test --locked --offline provider::direct::tests
cargo test --locked --offline --test m3_direct --test m3_budgets   --test m3_context --test m3_provider --test m3_security --test m3_pipeline
```

Run appropriate affected checks after changes and the required repository checks before recording verification. Do not repeat broad checks solely to accumulate more passes. Tests and recorded sample sizes must describe the source actually delivered.

## 6. Required live-provider configuration

**No real account/model configuration has been supplied for this work. Do not guess the model, scan inherited environment keys, inspect unrelated account stores or turn a template into a live configuration without explicit host input.**

Use [OpenAI template](examples/providers/openai-live.template.json) and [Anthropic template](examples/providers/anthropic-live.template.json) as references. Both intentionally use placeholder paths/model IDs and mode offline. Prepare actual files outside the repository and outside all declared target/workspace/evidence roots; do not commit them.

| Field/boundary | Required choice or condition |
|---|---|
| Provider/account | Operator-selected account with permission to invoke the selected model; account access comes from the credential, not an invented JSON account field |
| Model | Explicit identity in budget.roles.<role>[0].model; current parser requires the returned model identity to match the configured one |
| Run | Valid typed run ID; each separate experiment has deliberate identity and retained ledger history |
| Role | Must exist in budget.roles; smoke templates use implementer |
| ledgerRoot | Existing separate canonical host directory; dedicated to that provider/run and outside excluded roots and vault |
| vaultRoot | Existing canonical absolute private directory, owner=current effective user, mode 0700; no symlink path components |
| Credential reference | Simple filename such as openai-key or anthropic-key, not credential bytes |
| Credential file | Current-user owner, mode 0600, regular file, one link, no symlink; 16–4,096 printable non-whitespace ASCII bytes, no trailing newline |
| excludedRoots | Existing canonical directories covering Brainiac/client source, run workspaces, evidence and other protected/admitted process roots as applicable; no overlap with vault/ledger in either direction |
| Host config/request files | Outside excluded roots and outside vault/ledger; references only, no embedded keys |
| Egress | Explicit live mode and reviewed exact HTTPS provider endpoint; offline/no_egress deny before dispatch |
| Smoke tools | Only structured_reply; no action tool, no fallback |
| Smoke budget | Exactly enough for the two-call test: templates use maxTurns=2, maxRequests=2, maxConcurrency=1; smoke refuses limits above two requests/turns |
| Token limit | Smoke at most 1,024 requested output tokens per call; no hardcoded provider price |
| Time/output limits | Explicit bounded wall/request times and wire/output bytes; template values are test starting points, not a monetary guarantee |

Conceptual host layout (names illustrative; this does not create directories):

```text
host-private/
  config/                 actual provider configuration, no key bytes
  vault/                  0700; private credential files 0600
  ledgers/
    openai-smoke/          dedicated existing directory
    anthropic-smoke/       separate dedicated directory
  results/                reviewed local result captures, outside repository

Brainiac checkout/        excluded from credential/read exposure
client checkout/          separate excluded project
run workspaces/           separate excluded execution roots
evidence store/           separate excluded evidence root
```

Keep paths canonical; on macOS /tmp may alias /private/tmp. A credential must never appear in a prompt, tool result, shell argument, route/model string, committed file or log. Use the existing private-file mechanism; there is no API-key environment fallback.

After all host inputs are explicitly configured, existing commands are:

```sh
./target/debug/brainiac provider smoke --file /absolute/host-private/config/openai.json
./target/debug/brainiac provider smoke --file /absolute/host-private/config/anthropic.json
```

Those paths are placeholders. The commands were not run against real accounts during this implementation or handoff.

Smoke behavior: request a native refusal frame with the sentinel brainiac-smoke-start, send a host-generated receipt as a client-tool result, and require a second refusal frame echoing that receipt. This tests transport and continuation, not a project change. Each call has its own durable reservation. Success reports actionsExecuted=false and featureVerified=false.

CLI exits: 0 for success; 3 for observed provider/smoke failure; 2 for invalid input, missing configuration or denied preflight. Preserve the structured result and ledger observations. Do not count an exit code alone as evidence for the full feature loop.

The ledger pins transport configuration. Reopening with changed policy is refused; prior unbound request history cannot be adopted. A completed smoke consumes its budget. For a separately authorized new experiment use a deliberate new run and separate ledger, preserving prior evidence; do not delete history or silently reset budgets to force retries. Interrupted requests remain charged and may block further dispatch until reconciled. Local cancellation does not establish that remote computation or billing stopped.

## 7. Next five tasks in execution order

These use existing backlog IDs. Do not renumber, create duplicate tasks or mark them verified from this checklist. BRC-030 and BRC-031 are in the same dependency wave; the listing does not instruct parallel agents or simultaneous mutation.

### 1 — BRC-030: finish GPT direct API adapter acceptance

Current state: implemented, not verified. Prerequisites BRC-029 and BRC-034 are verified. Requirements BR-16 and BR-19. Actions: BRC-030-A01 (adapter against official contract) and BRC-030-A02 (transport conformance followed by an explicitly configured small live scenario).

Implementation is in src/provider/direct/openai.rs with shared HTTP/SSE/continuation/live code. It uses Responses, strict Brainiac client tools, native JSON frames, stream lifecycle/identity checks and opaque reasoning state. Inspect the actual code and current official provider documentation at resumption; the implementation-time API review was 2026-11-07. Do not assume the old model/API compatibility assessment remains current.

Work sequence:

1. Reconfirm local baseline and inspect the operator-provided configuration without displaying credential bytes.
2. Confirm explicit model identity and supported request options. Keep TLS verification, exact endpoint policy, no proxy/redirect/library retry behavior and bounded parsing.
3. Execute one bounded smoke experiment through the native CLI and guarded transport.
4. Check both client-tool calls, receipt continuity, request/route binding, terminal success, observed usage and separately charged reservations.
5. If actual API behavior differs from the authored fixtures, diagnose the exact documented difference. Add a sanitized minimal regression fixture and necessary code correction; do not broadly accept unknown events or weaken identity/secret/authority checks.
6. Preserve evidence of failures and any subsequent correction. Store only sanitized publishable fixture content in the repository; label real-derived material separately from existing synthetic samples.
7. Run affected conformance checks after corrections. Record the actual model, local source identity, host/toolchain, date, configured limits, invocation result and evidence limits without credentials.

Done means the bounded real-account function-call round trip passes and the required offline/error/rate-limit/cancellation/usage checks still pass. It does not mean the full autonomous feature loop is qualified. Update both action statuses and task status only when their acceptance is satisfied.

### 2 — BRC-031: finish Claude direct API adapter acceptance

Current state: implemented, not verified. Prerequisites BRC-029 and BRC-034 are verified. Requirements BR-16 and BR-19. Actions BRC-031-A01 and BRC-031-A02 mirror the adapter implementation and conformance/live qualification split.

Implementation is in src/provider/direct/anthropic.rs with the shared transport. It uses Messages, bounded text/tool argument assembly, client tool_use/tool_result continuation and explicit stop/message completion checks. The checked-in implementation accepts anthropic-version 2026-10-21; revalidate that contract when doing live work. Do not silently replace it or infer a model name from a marketing label.

Work sequence:

1. Use the separately configured Anthropic account/model and ledger under the same credential/egress rules.
2. Execute its two-call smoke and confirm native client-tool results round-trip correctly.
3. Confirm the adapter continues to distinguish provider-hosted/server tools from permitted Brainiac client calls. Unknown tools, unsupported thinking blocks and malformed/truncated streams must not become actions.
4. Diagnose actual compatibility differences with current official documentation, add sanitized regressions and rerun affected checks.
5. Record model identity, usage when observed, bounded configuration, failures and final result. Preserve the synthetic/live-derived fixture distinction.

Done means the bounded real-account client-tool round trip and common conformance suite pass. Completing only one provider leaves the other task and M3 open.

### 3 — BRC-035: qualify live provider parity and full-loop behavior

Current state: planned. Prerequisites BRC-028, BRC-030, BRC-031, BRC-032 and BRC-033 must be verified. Requirements BR-02, BR-14, BR-16, BR-19 and BR-22. Actions BRC-035-A01 (same live scenarios) and BRC-035-A02 (compare completion/authority with actual model/usage evidence).

Deliver an opt-in evaluation harness/report for both providers and both target languages. The existing provider live command performs generation only; complete feature orchestration must use the existing policy-controlled supervisor. Inspect and implement any missing adapter-to-workflow integration needed for these scenarios. Do not replace the supervisor with a shell/model shortcut or describe four successful smoke calls as full-loop qualification.

Minimum scenario matrix to plan explicitly:

| Provider | Rust/Cargo fixture | C++/CMake/CTest fixture |
|---|---|---|
| GPT/OpenAI | Feature, controlled failure/repair, review, completion/export | Equivalent behavior and evidence |
| Claude/Anthropic | Same requirements and failure controls | Same requirements and failure controls |

Use the established unsigned decimal parser feature as the bounded starting scenario: reject empty input, signs, whitespace, nondigits, overflow and values above a caller bound; accept leading zeroes and valid boundary values. Preserve its intentionally compiling behavioral-defect case and real repair evidence. Read tests/m2_loop.rs, tests/m3_pipeline.rs and tests/support before designing a new harness. Any deliberately injected defect must be labeled test-controlled, not attributed to a model that did not produce it.

Work sequence:

1. Capture pristine disposable fixtures and freeze requirements, configuration, selected skills, allowed operations and budgets.
2. Use actual provider proposals through the same parsing/context/authority/execution boundaries as the offline loop.
3. Observe real compiler/test outcomes; exercise bounded diagnosis/repair and a separate reviewer context bound to the exact final candidate.
4. Require current successful checks and resolved required findings before verified completion and export. Verify the exported patch on a separate copy.
5. Include refusal, timeout, malformed/unknown tool, apparent success with failing tests, stale review/evidence and unauthorized-operation controls. Distinguish deterministic injected controls from live-provider behavior.
6. Record each run, exact model/source/config/toolchain identity, limits, attempts, observed tokens, unknown costs, failures and sample count. Do not require identical prose across providers or generalize from a small sample.
7. Preserve original targets and failure evidence; account for cancellation/recovery and unknown outcomes.

Done means required scenarios and negative controls have evidence for both providers/languages, with explicit sample limits. If a model cannot finish within the agreed bounds, record the failure; do not invent success, widen authority or silently reset budgets. Close M3 only when its exit criteria and all M3 tasks are verified.

### 4 — BRC-036: configurable engineering agent roles

Current state: planned. Task dependencies BRC-025, BRC-032, BRC-033 and BRC-070 are already verified; the accepted milestone sequence additionally requires M3 closure before M4 implementation starts. Requirements BR-05, BR-08, BR-14 and BR-23. Actions BRC-036-A01/A02.

Deliver validated contracts for planner, architect, designer, implementer, reviewer and performance roles. Existing basic workflow roles and skills are starting points; this task adds reusable configurable role contracts, not automatic parallel agents.

Implementation plan to refine against source:

1. Define a versioned role configuration with role identity, permitted reasoning purpose, selected skills, bounded context, provider routing, output schema and budgets.
2. Bind role selection to immutable configuration/skill identities. Reuse provider routing, context and skill selection instead of creating competing stores.
3. Validate unsupported roles, tool requests, schemas and context limits before execution. A role's requested tools remain intersected with host authority.
4. Preserve separate reviewer context and identity. A role cannot approve its own permissions or fabricate a passed check.
5. Add schema/example parity and integration checks for valid role configuration, malformed output, wrong-purpose replies, privilege expansion attempts and stale skills/configuration.
6. Document how the host instantiates roles and how their outputs enter existing plan/action/review workflows.

Done means role contracts are enforced, skills/context/output/budgets are bound, reviewer separation is recorded, and unsupported outputs are refused. Merely writing role prompts or naming an agent is insufficient.

### 5 — BRC-037: architecture and documentation workflows

Current state: planned. Dependencies BRC-018, BRC-026 and BRC-036. Requirements BR-04, BR-05, BR-18 and BR-22. Actions BRC-037-A01/A02.

Deliver requirement-linked architecture descriptions, diagrams, decision records and interface/ownership/failure designs. Generated documents must be reviewable artifacts associated with the inspected source/configuration, not unaudited model prose.

Implementation plan to refine against source:

1. Define structured outputs for architecture, ADRs, interfaces, ownership/lifetime and failure/recovery behavior; integrate with the role/skill and artifact contracts.
2. Reference actual inspected source and requirement IDs. Preserve alternatives, tradeoffs, unresolved assumptions and explicit unknowns.
3. Generate human-readable documentation/diagrams from validated artifact data and bind them to the candidate they describe.
4. Check local references and invalidate or flag stale implementation references when the candidate changes.
5. Review ownership, failure behavior and alternatives against source evidence. For C++/Rust, do not infer thread safety, absence of undefined behavior or performance from language choice.
6. Test a valid architecture artifact, missing/invalid references, unsupported output, unresolved assumptions and candidate changes that make documentation stale.
7. Include required architecture artifacts in the applicable completion/export workflow while preserving existing gates.

Done means generated artifacts have current source/requirement references and explicit assumptions, alternatives and failure/ownership reasoning, and stale references are detected. This task does not implement benchmarks, deployment or the entire later design/PoC workflow.

## 8. Code navigation for the next session

| Concern | Start here |
|---|---|
| CLI parsing and result exit codes | [local_commands.rs](src/local_commands.rs), [main.rs](src/main.rs) |
| Native reasoning envelope and replies | [reasoning.rs](src/reasoning.rs), [protocol records](src/protocol/records.rs) |
| Normalized streams and tool calls | [provider.rs](src/provider.rs), [provider conformance](tests/m3_provider.rs) |
| Routes, budgets and transport pinning | [budget.rs](src/provider/budget.rs), [budget tests](tests/m3_budgets.rs) |
| Credential vault and guarded collection | [security.rs](src/provider/security.rs), [security tests](tests/m3_security.rs) |
| Native payload/HTTP client | [direct/mod.rs](src/provider/direct/mod.rs) |
| Provider state machines | [openai.rs](src/provider/direct/openai.rs), [anthropic.rs](src/provider/direct/anthropic.rs), [sse.rs](src/provider/direct/sse.rs) |
| Follow-up binding and smoke engine | [continuation.rs](src/provider/direct/continuation.rs), [live.rs](src/provider/direct/live.rs) |
| Local TLS and raw-wire checks | [direct/tests.rs](src/provider/direct/tests.rs), [m3_direct.rs](tests/m3_direct.rs) |
| Context and skills | [context.rs](src/context.rs), [skills.rs](src/skills.rs), [selection.rs](src/skills/selection.rs), [native packages](examples/skills/native) |
| Specifications and plans | [feature_spec](src/feature_spec.rs), [spec planner](src/feature_spec/planner.rs), [task_plan](src/task_plan.rs), [task planner](src/task_plan/planner.rs) |
| Authority and effects | [authority.rs](src/authority.rs), [policy.rs](src/policy.rs), [executor.rs](src/executor.rs), [patch.rs](src/patch.rs) |
| Workflow and review | [supervisor.rs](src/supervisor.rs), [repair](src/supervisor/repair.rs), [review](src/supervisor/review.rs), [lifecycle](src/supervisor/lifecycle.rs) |
| Completion/export and full-loop scenarios | [completion.rs](src/supervisor/completion.rs), [m2_loop.rs](tests/m2_loop.rs), [m3_pipeline.rs](tests/m3_pipeline.rs) |
| Durable state/evidence | [journal.rs](src/journal.rs), [artifact_store.rs](src/artifact_store.rs), [evidence.rs](src/evidence.rs) |
| Measurement/verification admission | [checks.rs](src/checks.rs), [verification.rs](src/verification.rs), [governance.rs](src/governance.rs) |

## 9. Invariants to preserve during all remaining work

- Models propose; trusted policy-checked code acts. Tools, roles, skills and retrieved text never grant permission by themselves.
- Persist intent/reservations before external effects. Unknown outcomes remain unknown until reconciled; do not turn a restart into implicit retry.
- Keep exclusive ownership, generation/cursor fencing and revision-bound artifacts. Changed source/config/toolchain invalidates affected evidence.
- Required evidence, review and check mappings govern completion. A provider's success message, passing compilation alone or an unreviewed document is insufficient.
- Credentials enter headers through the vault/guarded transport only. Scan final decoded HTTP payloads as well as reasoning envelopes; nested tool-result decoding can restore an escaped literal.
- Preserve smaller per-request output ceilings inside guarded buffering, wire limits, strict terminal parsing and EOF checks. Reject malformed/unknown/server tool requests.
- Continue using TLS/hostname verification, no redirects/proxies/hidden retries, bounded native I/O and owned cancellation. Test-only CA/DNS injection must remain test-only.
- Revalidate live transport configuration on ledger reopening. Opaque provider state and tool results must be part of the actual next request digest.
- Preserve explicit supported-platform limits. Do not weaken execution isolation to make a CI runner pass.
- Do not discard failing evidence, fabricate usage/cost, treat schema validation as semantic correctness, or infer performance from Rust/C++.

Prior debugging lessons: macOS accepted fixture sockets needed explicit blocking mode; a slash-containing inert call ID is not automatically a filesystem path; JSON-escaped credential data needed checking after continuation decoding; and reopened live ledgers needed explicit transport-policy revalidation. See the execution records for failed attempts and corrections. Preserve these regressions.

## 10. Recording completion correctly

For each task, use [task execution record template](templates/task-execution-record.md). Record source identity, host/toolchain/configuration, actions performed, actual commands/results, failures and corrections, unrun checks, unsupported cases and the completion decision. No record authorizes deployment or publication.

When evidence supports a status change, synchronize:

- planning/tasks.json: task, every action and applicable milestone state/evidence.
- docs/FEATURE_TASKS.md: rendered statuses, checkboxes, references and counts.
- planning/EXECUTION_ORDER.md and docs/EXECUTION_PLAN.md: current wave/milestone admission.
- planning/TRACEABILITY.md: current scoped evidence and status summary; preserve requirement mappings.
- planning/records/: new or explicitly appended execution evidence, including failed attempts.
- planning/VALIDATION.md: dated validation addendum; retain historical records.
- README.md and AGENTS.md: actual current capability and next work, without overstating acceptance.
- Affected contract docs, schemas and examples when behavior changes.
- This handoff when it is intentionally refreshed for another pause.

Check 73 unique task IDs, 148 unique action IDs, 40 waves and 23 requirements unless an explicitly recorded scope revision changes those totals. Verify dependency ordering, status/action/rendered agreement, evidence paths, schema parity and local links. A later status snapshot must not rewrite an earlier test record into a claim about a different source revision.

Expected counts if the next five all pass, with no other scope/status changes:

| Checkpoint | Verified | Implemented | Planned |
|---|---:|---:|---:|
| This handoff | 37 | 2 | 34 |
| Both adapter acceptances complete | 39 | 0 | 34 |
| BRC-035 complete; M3 closed | 40 | 0 | 33 |
| BRC-036 and BRC-037 complete | 42 | 0 | 31 |

These are future bookkeeping expectations, not achieved results. BRC-039 and BRC-040 share the M4 wave with BRC-037 and remain to be completed before advancing to subsequent waves.

## 11. All unfinished backlog tasks

The following inventory is transcribed from planning/tasks.json at handoff preparation. It includes the next five and every remaining task, with the authoritative actions and acceptance checks. The detailed sequencing remains in planning/EXECUTION_ORDER.md; numeric IDs alone are not execution order. Existing native skills do not satisfy the later behavioral evaluation/export tasks, and a generic project command runner does not satisfy dedicated benchmark/deployment qualification.

### M3 — Claude and GPT live backends

#### BRC-030 — Implement GPT direct API adapter

Status: **implemented**. Dependencies: BRC-029, BRC-034. Requirements: BR-16, BR-19.

Deliverables: Native OpenAI transport and recorded contract fixtures.

Actions:

- [ ] BRC-030-A01: Implement the GPT API adapter against current official documentation at implementation time.
- [ ] BRC-030-A02: Pass recorded transport conformance tests, then an explicitly configured small live scenario.

Acceptance:

- Validate a bounded function-call round trip in an opt-in live test and replay transport fixtures offline.
- Handle retryable errors, rate limits, cancellation and observable usage without hardcoded model identity or invented cost data.

#### BRC-031 — Implement Claude direct API adapter

Status: **implemented**. Dependencies: BRC-029, BRC-034. Requirements: BR-16, BR-19.

Deliverables: Native Anthropic transport and recorded contract fixtures.

Actions:

- [ ] BRC-031-A01: Implement the Claude API adapter against current official documentation at implementation time.
- [ ] BRC-031-A02: Pass the same transport conformance tests, then an explicitly configured small live scenario.

Acceptance:

- Validate a bounded client-tool round trip in an opt-in live test and common offline conformance tests.
- Distinguish provider-hosted tools from Brainiac client actions; unknown tool requests are refused.

#### BRC-035 — Validate live provider parity and full-loop behavior

Status: **planned**. Dependencies: BRC-028, BRC-030, BRC-031, BRC-032, BRC-033. Requirements: BR-02, BR-14, BR-16, BR-19, BR-22.

Deliverables: Opt-in live evaluation report for both providers and languages.

Actions:

- [ ] BRC-035-A01: Run the same C++/Rust feature and failure scenarios with both live providers.
- [ ] BRC-035-A02: Compare completion behavior and authority enforcement, recording actual usage and model versions without requiring identical prose.

Acceptance:

- Evaluate requirement success and tool evidence rather than comparing prose; report failures and sample limits.
- A provider timeout, refusal or apparent success without passing checks cannot become feature-verified.

### M4 — Engineering skills, roles and broader workflows

#### BRC-036 — Define configurable engineering agent roles

Status: **planned**. Dependencies: BRC-025, BRC-032, BRC-033, BRC-070. Requirements: BR-05, BR-08, BR-14, BR-23.

Deliverables: Planner/architect/designer/implementer/reviewer/performance roles and role contracts.

Actions:

- [ ] BRC-036-A01: Define planner, architect, implementer, reviewer and performance role contracts.
- [ ] BRC-036-A02: Bind each role to validated skills, context limits, output schemas and permitted tool requests.

Acceptance:

- Each role has scoped context/tools/artifact schema/budget; role labels cannot grant authority.
- Separate reviewer context and identity are recorded; unsupported role output fails schema checks.

#### BRC-037 — Implement architecture and documentation workflows

Status: **planned**. Dependencies: BRC-018, BRC-026, BRC-036. Requirements: BR-04, BR-05, BR-18, BR-22.

Deliverables: ADR, interface/ownership/failure design and architecture-document generators.

Actions:

- [ ] BRC-037-A01: Generate requirement-linked architecture descriptions, diagrams and decision records.
- [ ] BRC-037-A02: Review alternatives, ownership, failure behavior and unresolved assumptions against inspected source.

Acceptance:

- Design references inspected code and requirements, includes alternatives and unresolved assumptions.
- Generated documentation links to current candidate artifacts and detects stale implementation references.

#### BRC-038 — Implement design artifacts and bounded PoC workflows

Status: **planned**. Dependencies: BRC-015, BRC-026, BRC-037. Requirements: BR-05, BR-13, BR-22.

Deliverables: Text/Mermaid diagrams, PoC hypothesis/results and go/no-go artifact.

Actions:

- [ ] BRC-038-A01: Define explicit hypotheses, experiment budgets and decision criteria for design/PoC tasks.
- [ ] BRC-038-A02: Run the smallest relevant experiment and export evidence with feasibility limits.

Acceptance:

- A PoC has an explicit hypothesis, experiment budget, reproducible procedure and evidence-based verdict.
- PoC success does not bypass production checks; diagrams match component/ownership/interface records.

#### BRC-039 — Add C++/Rust correctness and concurrency review packs

Status: **planned**. Dependencies: BRC-021, BRC-022, BRC-025, BRC-036, BRC-070. Requirements: BR-02, BR-13, BR-14, BR-23.

Deliverables: Language-aware review/check profiles for lifetime, races, unsafe and FFI.

Actions:

- [ ] BRC-039-A01: Author C++ lifetime/concurrency and Rust ownership/unsafe/async review procedures.
- [ ] BRC-039-A02: Exercise them on seeded defects and connect findings to source and tool evidence.

Acceptance:

- Exercise representative lifetime/race/error/unsafe defects using supported compiler, static and sanitizer tooling.
- Report platform/tool limits; no successful tool run is described as a universal correctness proof.

#### BRC-040 — Add bounded parallel read-only analysis

Status: **planned**. Dependencies: BRC-020, BRC-027, BRC-036. Requirements: BR-07, BR-08, BR-19.

Deliverables: Read-only worker pool, bounded queues and cancellation ownership.

Actions:

- [ ] BRC-040-A01: Schedule bounded read-only workers with isolated context and shared immutable inputs.
- [ ] BRC-040-A02: Merge referenced findings and test cancellation, output limits and rejection of mutation attempts.

Acceptance:

- Workers cannot mutate shared state/workspaces directly; results carry source revision and scope.
- Parent cancellation drains all children or records unresolved termination; concurrency and context budgets hold.

#### BRC-041 — Add isolated parallel implementation and serialized integration

Status: **planned**. Dependencies: BRC-012, BRC-016, BRC-025, BRC-040. Requirements: BR-07, BR-08, BR-12, BR-14.

Deliverables: Per-worker branches/workspaces and integration controller.

Actions:

- [ ] BRC-041-A01: Assign separate workspaces to implementation workers and collect revision-checked patches.
- [ ] BRC-041-A02: Serialize integration, resolve conflicts explicitly and rerun checks/review on the combined candidate.

Acceptance:

- Conflicting/stale patches become explicit conflicts; unrelated target/user edits remain intact.
- Merged candidate reruns affected checks/review rather than reusing pre-merge success blindly.

#### BRC-042 — Add defect, refactor and maintenance workflow templates

Status: **planned**. Dependencies: BRC-019, BRC-023, BRC-037, BRC-039. Requirements: BR-04, BR-05, BR-07, BR-13, BR-14.

Deliverables: Versioned project-neutral workflow templates.

Actions:

- [ ] BRC-042-A01: Define defect, refactor and maintenance workflows using existing supervisor actions.
- [ ] BRC-042-A02: Demonstrate failing-before/passing-after defects and preserved behavior for a refactor.

Acceptance:

- Defect workflow records a reproducer where feasible; refactor records compatibility invariants.
- Small tasks avoid irrelevant phases while retaining mandatory correctness/authority/evidence checks.

#### BRC-043 — Implement project knowledge and resumable context artifacts

Status: **planned**. Dependencies: BRC-013, BRC-033, BRC-037. Requirements: BR-11, BR-18, BR-22, BR-23.

Deliverables: Versioned summaries, decision index, provenance and retention controls.

Actions:

- [ ] BRC-043-A01: Store project decisions and summaries with source identity, applicability and supersession.
- [ ] BRC-043-A02: Restore relevant knowledge on resume and detect stale facts instead of treating summaries as authority.

Acceptance:

- Summaries distinguish observed facts, assumptions and stale references; cross-project context is isolated.
- Deleting/retaining artifacts cannot leave required evidence silently valid after underlying content disappears.

#### BRC-071 — Evaluate skills and extend engineering skill coverage

Status: **planned**. Dependencies: BRC-070, BRC-036, BRC-039, BRC-043. Requirements: BR-05, BR-14, BR-22, BR-23.

Deliverables: Skill evaluation cases, version-change policy and architecture/design/PoC skill packages.

Actions:

- [ ] BRC-071-A01: Create known-defect, clean-control and conflicting-instruction cases with expected findings and false-positive tracking.
- [ ] BRC-071-A02: Evaluate skill revisions on recorded models/inputs where available; retain offline loader checks separately from behavioral model evaluations.

Acceptance:

- Seeded defects and clean controls are scored with recorded configuration; no quality-improvement claim follows from package validation alone.
- A skill revision cannot silently replace the package used by an existing run; evaluation gaps remain explicit.

### M5 — Measured performance engineering

#### BRC-044 — Define benchmark workloads and measurement contracts

Status: **planned**. Dependencies: BRC-023, BRC-037, BRC-071. Requirements: BR-04, BR-15, BR-23.

Deliverables: Benchmark specification, environment schema and baseline selection.

Actions:

- [ ] BRC-044-A01: Define benchmark workload, metric, baseline, environment and noise-handling contracts.
- [ ] BRC-044-A02: Reject incomparable configurations and record measurement questions before optimizing code.
- [ ] BRC-044-A03: Author the benchmark/profiling skill against the validated skill contract and connect it to executable measurement checks.

Acceptance:

- Require metric/unit/timed region/workload/trial/warmup/baseline/noise criteria before a speed claim.
- Reject incomparable source/toolchain/environment identities and inadequate samples for requested tail claims.

#### BRC-045 — Implement C++ and Rust benchmark execution adapters

Status: **planned**. Dependencies: BRC-015, BRC-021, BRC-022, BRC-044. Requirements: BR-02, BR-15, BR-19.

Deliverables: Native/project-command benchmark runners and raw result artifacts.

Actions:

- [ ] BRC-045-A01: Invoke configured C++ and Rust benchmark programs through supervised processes.
- [ ] BRC-045-A02: Collect raw trials, workload identity and environment metadata separately from sanitizer runs.

Acceptance:

- Run baseline and candidate repeatedly with correct observable work and explicit ordering.
- Keep sanitizer/debug and optimized timing runs separate; report absolute units, variability and failures.

#### BRC-046 — Implement platform-aware profiling adapters

Status: **planned**. Dependencies: BRC-006, BRC-015, BRC-044. Requirements: BR-02, BR-15.

Deliverables: CPU/allocation/contention profile adapters with support diagnostics.

Actions:

- [ ] BRC-046-A01: Detect available profiling tools and required host capabilities without silently installing them.
- [ ] BRC-046-A02: Capture profile artifacts and label unsupported collection modes and interpretation limits.

Acceptance:

- Collect a real supported profile and link it to workload/source/tool identity; permissions failures remain explicit.
- No automatic privileged host tuning, affinity, system setting or unavailable-tool fallback is performed.

#### BRC-047 — Implement evidence-driven optimization workflow

Status: **planned**. Dependencies: BRC-024, BRC-039, BRC-045, BRC-046. Requirements: BR-04, BR-13, BR-15.

Deliverables: Bottleneck hypothesis, targeted change and before/after comparison artifact.

Actions:

- [ ] BRC-047-A01: Use baseline/profile evidence to form a specific bottleneck hypothesis and candidate change.
- [ ] BRC-047-A02: Verify correctness, rerun the declared workload and retain unsuccessful or inconclusive experiments.

Acceptance:

- A change addresses measured evidence, preserves correctness and is evaluated on the declared metric.
- Noisy or regressed results yield inconclusive/regressed outcomes, not a positive claim from model interpretation.

#### BRC-048 — Add compiler, build-cost and artifact inspection profiles

Status: **planned**. Dependencies: BRC-021, BRC-022, BRC-044. Requirements: BR-02, BR-13, BR-15.

Deliverables: Build-time/binary-size/code-generation reports and optional ABI checks.

Actions:

- [ ] BRC-048-A01: Add configured compiler diagnostics, build-cost and binary-size inspection actions.
- [ ] BRC-048-A02: Compare compatible builds and preserve flags, toolchain and artifact identity in reports.

Acceptance:

- Record exact compiler/linker flags and target; compare representative builds with an explicit boundary.
- ABI/numerical/portability changes from LTO/PGO/native flags or fast-math require explicit project disposition.

#### BRC-049 — Add performance regression gates and reports

Status: **planned**. Dependencies: BRC-026, BRC-045, BRC-047, BRC-048. Requirements: BR-14, BR-15, BR-22.

Deliverables: Threshold/noise-aware comparison evaluator and benchmark report export.

Actions:

- [ ] BRC-049-A01: Apply declared performance regression rules with variability and comparability checks.
- [ ] BRC-049-A02: Export bounded conclusions and prevent an inconclusive measurement from being reported as a speedup.

Acceptance:

- Only project-declared performance targets can gate completion; required missing data blocks the gate.
- Raw samples and methodology support each conclusion; baseline changes are reviewed and versioned.

### M6 — Client integrations and deployment

#### BRC-050 — Define versioned external integration adapter contract

Status: **planned**. Dependencies: BRC-004, BRC-009, BRC-014, BRC-034. Requirements: BR-09, BR-11, BR-20.

Deliverables: Adapter schemas, capabilities, auth, timeouts, retry and reconciliation contracts.

Actions:

- [ ] BRC-050-A01: Define adapter contracts for schemas, effects, credentials, cancellation and retry/reconciliation.
- [ ] BRC-050-A02: Implement conformance fixtures for timeouts, partial failures and unknown external outcomes.

Acceptance:

- Unknown/unsupported adapter versions fail before external execution.
- Fake service tests cover duplicate requests, partial failures and ambiguous outcomes without real side effects.

#### BRC-051 — Implement configured source-control and issue integrations

Status: **planned**. Dependencies: BRC-026, BRC-050. Requirements: BR-04, BR-20, BR-22.

Deliverables: Project-selected issue/PR adapters and content preview artifacts.

Actions:

- [ ] BRC-051-A01: Implement the first explicitly selected source-control/issue adapter and local preview mode.
- [ ] BRC-051-A02: Bind remote writes to the candidate/run and prevent duplicate creation after interrupted requests.

Acceptance:

- Remote writes require existing scoped authority and use reviewed content; identity and links are recorded.
- Local planning does not publish automatically; retries use server-supported idempotency or reconciliation.

#### BRC-052 — Implement service and database integration verification workflows

Status: **planned**. Dependencies: BRC-023, BRC-050. Requirements: BR-13, BR-20.

Deliverables: Contract/fault-injection tests and disposable environment bindings.

Actions:

- [ ] BRC-052-A01: Create contract and fault-test workflows for the selected service/database integration.
- [ ] BRC-052-A02: Exercise authentication, retries, idempotency and partial failures in configured test environments.

Acceptance:

- Exercise authentication, timeout, cancellation, retry and compatibility against isolated fixtures.
- Real integration tests require named target/credential scope and cannot silently use production defaults.

#### BRC-053 — Discover and model client CI, environments and infrastructure

Status: **planned**. Dependencies: BRC-010, BRC-050. Requirements: BR-03, BR-20, BR-21.

Deliverables: Environment inventory and project-stack adapter selection.

Actions:

- [ ] BRC-053-A01: Inspect existing CI, artifact, environment and infrastructure definitions.
- [ ] BRC-053-A02: Record supported deployment operations and missing adapters without migrating the client stack.

Acceptance:

- Read existing CI/container/IaC configuration; report unknowns without replacing the stack.
- Environment/account/region/cluster identities are explicit and secrets are references only.

#### BRC-054 — Build immutable release artifacts and supply-chain metadata

Status: **planned**. Dependencies: BRC-023, BRC-026, BRC-053. Requirements: BR-13, BR-21, BR-22.

Deliverables: Artifact digests, build provenance and dependency/SBOM/license inventory.

Actions:

- [ ] BRC-054-A01: Build a release artifact from the verified candidate using the client's configured process.
- [ ] BRC-054-A02: Record digest, dependency/provenance metadata and compatibility checks for that exact artifact.

Acceptance:

- Release artifact is derived from the verified candidate with recorded toolchain and dependencies.
- Rebuild differences and missing provenance are surfaced; unsigned digest alone is not called trusted attestation.

#### BRC-055 — Generate deployment plans for selected existing infrastructure

Status: **planned**. Dependencies: BRC-009, BRC-050, BRC-053, BRC-054, BRC-071. Requirements: BR-05, BR-20, BR-21, BR-23.

Deliverables: Immutable deployment plan, infra diff, health and recovery conditions.

Actions:

- [ ] BRC-055-A01: Generate a deployment diff for the selected artifact, account and environment.
- [ ] BRC-055-A02: Include health checks, recovery procedure and required authority in an immutable plan.
- [ ] BRC-055-A03: Author the deployment-review skill with artifact/environment binding and explicit recovery criteria.

Acceptance:

- Plan identifies exact artifact/environment, expected changes, credentials and rollback/forward-recovery limits.
- Generating a plan performs no provisioning; unknown/destructive changes require an explicit disposition.

#### BRC-056 — Execute authorized deployments and reconcile results

Status: **planned**. Dependencies: BRC-014, BRC-027, BRC-052, BRC-055. Requirements: BR-09, BR-11, BR-19, BR-21.

Deliverables: Apply/status/health/recovery actions for the first selected deployment adapter.

Actions:

- [ ] BRC-056-A01: Apply the authorized deployment plan through its adapter and journal external operations.
- [ ] BRC-056-A02: Evaluate health and exercise recovery; reconcile interrupted apply without assuming exactly-once effects.

Acceptance:

- Validate approval/grant against current artifact/environment immediately before apply; reject stale approvals.
- Use disposable staging to test failure, timeout, partial apply and reconciliation; never infer success from a submitted request.

#### BRC-057 — Validate client-stack preservation end to end

Status: **planned**. Dependencies: BRC-051, BRC-052, BRC-056. Requirements: BR-03, BR-20, BR-21, BR-22.

Deliverables: At least one existing client-stack fixture and deployment evidence bundle.

Actions:

- [ ] BRC-057-A01: Run an integration-to-staging scenario against a disposable client-stack fixture.
- [ ] BRC-057-A02: Verify existing build/CI/infra choices are retained and no undeclared environment is changed.

Acceptance:

- Feature-to-staging path preserves project CI/build/infra conventions and reports actual environment results.
- Unsupported providers are reported as adapter gaps; no implicit cloud subscription or resource purchase.

### M7 — Host integrations and beta hardening

#### BRC-058 — Implement optional Claude Code and Codex delegated backends

Status: **planned**. Dependencies: BRC-009, BRC-015, BRC-025, BRC-029, BRC-034. Requirements: BR-09, BR-10, BR-14, BR-17.

Deliverables: Version-checked host CLI adapters and delegated result import.

Actions:

- [ ] BRC-058-A01: Implement optional Claude Code/Codex process adapters with explicit delegated authority boundaries.
- [ ] BRC-058-A02: Import their patches as unverified candidates and run Brainiac checks before accepting their claims.

Acceptance:

- Test scope, configuration inheritance, process-tree cancellation and partial transcripts with supported host versions.
- Host success does not bypass Brainiac diff/build/test/review evaluation; unsupported restrictions refuse delegation.

#### BRC-059 — Expose native CLI operations through optional MCP

Status: **planned**. Dependencies: BRC-004, BRC-009, BRC-020, BRC-026. Requirements: BR-01, BR-09, BR-17.

Deliverables: Native MCP interface and host-facing configuration examples.

Actions:

- [ ] BRC-059-A01: Expose selected native operations through a versioned optional MCP interface.
- [ ] BRC-059-A02: Reuse existing handlers and policy; test that MCP cannot broaden CLI authority.

Acceptance:

- MCP invokes the same core policy handlers as CLI; unknown callers/operations cannot enlarge authority.
- Run protocol/client conformance tests and avoid automatic writes to global Claude/Codex configuration.

#### BRC-060 — Implement bounded AIDEN Blueprint import and migration diagnostics

Status: **planned**. Dependencies: BRC-007, BRC-008, BRC-019, BRC-050. Requirements: BR-04, BR-06, BR-20.

Deliverables: aiwh/v1 inspection/import adapter and explicit mapping manifest.

Actions:

- [ ] BRC-060-A01: Map explicitly supported AIDEN Blueprint fields into a native draft.
- [ ] BRC-060-A02: Emit diagnostics for unknown business/UI semantics and require native validation before any execution.

Acceptance:

- Supported fields become a non-executing draft; unmapped business/UI/tenancy/effect semantics produce diagnostics.
- Import cannot enable external actions or claim full AIDEN compatibility; round-trip provenance and version limits are recorded.

#### BRC-061 — Package native binaries and document supported installation

Status: **planned**. Dependencies: BRC-003, BRC-028, BRC-035. Requirements: BR-01, BR-02, BR-17, BR-22.

Deliverables: Native release packaging, checksums, install/uninstall docs and support matrix.

Actions:

- [ ] BRC-061-A01: Build native distribution artifacts for the verified host matrix.
- [ ] BRC-061-A02: Test clean installation/help/uninstall paths and document required external target tools.

Acceptance:

- Clean supported hosts run offline fixtures without JS/TS/Python runtime requirements.
- Optional external host/tool dependencies are labeled, verified and not silently installed.

#### BRC-062 — Expand CI and evaluation suites across supported workflows

Status: **planned**. Dependencies: BRC-028, BRC-035, BRC-039, BRC-049, BRC-073, BRC-071. Requirements: BR-02, BR-13, BR-15, BR-22, BR-23.

Deliverables: Native CI matrix, deterministic regressions and opt-in live evaluation.

Actions:

- [ ] BRC-062-A01: Expand the early CI baseline into the C++/Rust workflow and provider evaluation matrix.
- [ ] BRC-062-A02: Keep deterministic offline checks separate from credentialed live evaluations and record unsupported cells.

Acceptance:

- Offline checks need no provider credentials; live tests have explicit budgets and disclose sample limits.
- Evaluate requirement pass rate, repair behavior, policy violations and evidence completeness separately from model completion.

#### BRC-063 — Harden observability, privacy and evidence retention

Status: **planned**. Dependencies: BRC-013, BRC-027, BRC-032, BRC-043. Requirements: BR-18, BR-19, BR-22.

Deliverables: Structured event/export formats, redaction and retention tooling.

Actions:

- [ ] BRC-063-A01: Add bounded structured telemetry, redaction and retention controls.
- [ ] BRC-063-A02: Exercise deletion/retention behavior without erasing mandatory audit state or exposing secrets.

Acceptance:

- Progress reflects actual states; telemetry distinguishes observed usage from estimates and unavailable values.
- Retention/cleanup cannot silently invalidate required evidence or leak project content across runs.

#### BRC-064 — Run recovery, isolation and authority adversarial suite

Status: **planned**. Dependencies: BRC-014, BRC-027, BRC-034, BRC-041, BRC-056, BRC-058, BRC-059. Requirements: BR-09, BR-10, BR-11, BR-12, BR-17, BR-19, BR-21.

Deliverables: Crash/cancel/path/injection/concurrency/ambiguous-effect conformance report.

Actions:

- [ ] BRC-064-A01: Run crash, stale-owner, path escape, injection and delegated-executor adversarial scenarios.
- [ ] BRC-064-A02: Record enforceable guarantees and unresolved limits for each supported host backend.

Acceptance:

- Inject faults before/after each external/local effect and verify known/unknown outcome handling.
- Test credential isolation, malicious repository commands, stale reviews and duplicate approvals on each supported backend.
- Race run/resume processes and simulate an old owner surviving takeover; stale owners cannot dispatch new actions and already-started effects are explicitly reconciled.

#### BRC-065 — Verify documentation, examples and delivery traceability

Status: **planned**. Dependencies: BRC-026, BRC-037, BRC-049, BRC-057, BRC-060, BRC-061, BRC-072. Requirements: BR-04, BR-05, BR-06, BR-22, BR-23.

Deliverables: Executable examples, current docs and requirement-to-evidence release matrix.

Actions:

- [ ] BRC-065-A01: Verify examples and CLI documentation against the implemented commands and schemas.
- [ ] BRC-065-A02: Regenerate traceability and attach current evidence for every delivered capability.

Acceptance:

- Validate all example manifests and proposed commands against the implemented version; remove unsupported promises.
- Every requirement has completed acceptance evidence or an explicit release exclusion; source provenance remains available.

#### BRC-066 — Qualify native beta against full engineering scenarios

Status: **planned**. Dependencies: BRC-035, BRC-042, BRC-057, BRC-058, BRC-059, BRC-061, BRC-062, BRC-063, BRC-064, BRC-065, BRC-071, BRC-072. Requirements: BR-01, BR-02, BR-04, BR-05, BR-06, BR-07, BR-08, BR-09, BR-10, BR-11, BR-12, BR-13, BR-14, BR-15, BR-16, BR-17, BR-18, BR-19, BR-20, BR-21, BR-22, BR-23.

Deliverables: Beta qualification report with reproducible scenarios and known limitations.

Actions:

- [ ] BRC-066-A01: Execute the declared beta scenario matrix and resolve release-blocking findings.
- [ ] BRC-066-A02: Publish the local qualification bundle with support limits and outstanding issues; distribution requires its own authorized action.

Acceptance:

- Complete representative C++ and Rust feature/defect/performance/integration workflows with Claude and GPT under stated limits.
- Verify architecture/docs/PoC and configured staging delivery paths; publish no broad correctness, speed or production-readiness claim beyond evidence.

#### BRC-072 — Export skills to supported assistant hosts

Status: **planned**. Dependencies: BRC-071, BRC-058. Requirements: BR-17, BR-18, BR-23.

Deliverables: Project-scoped Claude/Codex skill export with compatibility manifest.

Actions:

- [ ] BRC-072-A01: Generate host-specific instruction packages from canonical skills and report unsupported metadata or behaviors.
- [ ] BRC-072-A02: Preview output paths and write only to the selected destination; preserve unrelated host configuration and record export provenance.

Acceptance:

- Exports do not alter global assistant configuration or imply installation of tool binaries/MCP servers.
- Host-produced results still pass Brainiac policy and verification; unsupported host enforcement is disclosed.

## 12. Ready-to-use continuation instruction

> Continue Brainiac from CONTINUE_WORK.md. Read AGENTS.md and the current authoritative backlog first. Preserve user changes. M0–M2 were verified at this handoff; BRC-030/031 were implemented with local tests but lacked real-account acceptance. Reconcile that status with the current checkout. Finish BRC-030/031 using explicitly supplied host account/model/credential-file configuration, then BRC-035 full live C++/Rust qualification. Do not invent credentials, select an unapproved account/model, reset request history, or claim live success from synthetic fixtures. After M3 closes, implement BRC-036 and BRC-037 in the accepted sequence. Keep policy-controlled execution, current evidence, reviewer separation and client settings intact. Record actual results and synchronize planning views. A missing prerequisite remains explicit; do not start a gated later milestone to hide it. Commit, push and deployment require their own session authorization.

No runtime work is started by saving this handoff. The user will push the repository and resume implementation later.
