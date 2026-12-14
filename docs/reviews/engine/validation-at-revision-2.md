# Planning validation record

Date: 2026-10-29. Scope: Brainiac planning artifacts only. Snapshot taken before M0 execution. Backlog revision at validation: 2 (`brainiac-backlog/v2`).

## Checks

- 73 unique implementation task IDs and 148 unique action IDs across eight milestones; every task and action remains `planned`.
- All 23 requirement IDs have task coverage; all task requirement/dependency references exist.
- Dependency graph is acyclic; each task has deliverables and at least two observable acceptance checks.
- Human-readable task sections, actions, dependencies, requirement references, deliverables and acceptance checks match the JSON backlog.
- All 40 execution waves contain every task exactly once; prerequisites appear in earlier waves and milestones remain ordered.
- Both project Blueprint examples and the shared workflow example parse as JSON; workflow dependencies are acyclic and actions carry contract versions.
- All 94 local Markdown links resolve across 29 repository files; source line anchors are within file bounds; code fences are balanced; generated text has no trailing whitespace.
- Existing `.gitattributes` was preserved and the verified Git root is the nested `brainiac/Brainiac` repository.

## Prior planning review corrections

1. Separated patchable source paths from action-specific writable build/scratch roots. A compiler/build script does not inherit patch authority.
2. Distinguished target-relative paths, configuration-bundle-relative references and supervisor-owned storage.
3. Added explicit workflow action contract versions.
4. Removed a conceptual dependency cycle between semantic validation and policy implementation; effective-grant admission has one owner.
5. Added cross-process run/workspace ownership, stale dispatch rejection and reconciliation of surviving operations before takeover.

## Revision 2 planning corrections

1. Split provisional scope/language selection from final foundation acceptance after storage/process experiments, eliminating a decision-before-evidence ordering problem.
2. Added early native checks/CI in M0; the later evaluation milestone expands those checks.
3. Added BR-23 and five explicit skill tasks for contract, loading, initial packages, behavioral evaluations and optional host exports.
4. Required skill loading and initial packages in the offline loop before live-provider qualification.
5. Defined the first complete fixture with an intentional portable behavioral defect, real compiler/test execution, bounded repair, independent review and recovery scenarios.
6. Added stable action IDs, an explicit dependency-valid schedule and a task execution evidence template.

Validation used temporary authoring checks outside the repository. It checked JSON parsing, references, graph order, action/status integrity, exact rendered backlog/traceability agreement, links, line anchors, code fences and whitespace. This revision has structural validation, not a new independent implementation review.

## Evidence limits

Structural validation of these examples is not validation against an implemented Brainiac runtime schema. No Brainiac executable, provider integration, build adapter, sandbox, deployment or performance feature exists yet. No model calls, target-project builds, benchmark runs or infrastructure operations were performed. Source analysis is bounded to inspected local paths; official provider documentation is cited in the integration design. A source link validates location, not every runtime claim.

The validation was performed with temporary authoring-time checks outside the product runtime. Brainiac's native implementation and conformance tests are backlog work. No Node.js, TypeScript, React or Python implementation dependency was added to Brainiac.

## 2026-11-06 implementation addendum

The planning-only evidence limits above describe the original 2026-10-29 snapshot. Current implementation has 22 verified tasks and 51 planned tasks; M0/M1 and M2-W01 are complete. BRC-021/BRC-022 add tested native project adapters. Their execution evidence and unsupported boundaries are recorded in [BRC-021/BRC-022](records/BRC-021-022.md). Full make check passes with 5 unit tests, 59 integration tests, 1 compile-fail doctest and the storage probe. Backlog action/status/dependency consistency and updated local links were checked after synchronization. This does not constitute an independent implementation review or qualification of other hosts.

## 2026-11-06 M2-W02 addendum

BRC-023 and BRC-069 are verified: 24 tasks verified, 49 planned. M2-W02 is complete and BRC-018 is ready. The governed Blueprint example validates, and make check passes with 5 unit tests, 70 integration tests, 1 compile-fail doctest and the storage probe. Current backlog/action statuses, dependencies, records, local links and input fingerprint are synchronized. [Evidence and limitations](records/BRC-023-069.md)

## 2026-11-06 M2-W03 addendum

BRC-018 and both actions are verified: 25 tasks verified, 48 planned. M2-W03 is complete; M2-W04 (BRC-019/BRC-070) has verified prerequisites. Nine new specification tests pass. Full make check exits 0 with formatting, warnings-denied Clippy, locked offline all-target build, 5 unit tests, 79 integration tests, 1 compile-fail doctest and the storage recovery/corruption probe. Four ignored child entrypoints remain exercised by parent tests. The specification Blueprint and both script templates validate. Task/action statuses, dependency-valid waves, rendered task sections, local links and the 124-file candidate fingerprint are checked after synchronization. [Evidence and limitations](records/BRC-018.md)

## 2026-11-07 M2-W04 addendum

BRC-019/BRC-070 and all four actions are verified: 27 tasks verified, 46 planned. M2-W04 is complete; M2-W05 BRC-020 has verified prerequisites. Ten new planning tests pass. The complete make check rerun exits 0 with formatting, warnings-denied Clippy, locked offline all-target build, 5 unit tests, 89 integration tests, 1 compile-fail doctest and the storage recovery/corruption probe. Four ignored child entrypoints remain driven by parent tests. Both native planning Blueprints, all five packages and the parser task-plan script validate. The earlier workspace_busy failure and unavailable optional PyYAML helper remain documented in the [execution record](records/BRC-019-070.md). Backlog/actions, dependencies, rendered task sections, local links and the 146-file candidate fingerprint were checked after synchronization. M2 remains open.

## 2026-11-07 M2-W05 addendum

BRC-020 and both actions are verified: 28 tasks verified, 45 planned. M2-W05 is complete; M2-W06 BRC-024/BRC-025/BRC-027 has verified prerequisites. Final make check exits 0 with formatting, warnings-denied Clippy, locked offline all-target build, 7 unit tests, 97 integration tests, 1 compile-fail doctest and the storage recovery/corruption probe. Five ignored child entrypoints remain driven by parent tests. Eight supervisor integration tests and two parent-driven crash tests cover real Rust/C++ execution, policy/budget/gate enforcement, retries, ownership and recovery. A separate synthetic schema-1 migration probe preserved attempt/event rows exactly; the design example passed native protocol parsing and digest checks. Backlog/action statuses, dependencies, rendered sections, local links and the 154-file candidate fingerprint were checked after synchronization. [Evidence and limitations](records/BRC-020.md). M2 remains open.

## 2026-11-07 M2-W06 addendum

BRC-024/BRC-025/BRC-027 and all six actions are verified: 31 tasks verified, 42 planned. M2-W06 is complete; BRC-026 in M2-W07 has verified prerequisites. Final make check exits 0 with formatting, warnings-denied Clippy, locked offline all-target build, 8 unit tests, 104 integration tests, 1 compile-fail doctest and storage recovery/corruption checks. Six ignored child entrypoints are driven by parent tests. Native examples parse/replay and the disposition binding matches canonical SHA-256. The inherited-lock regression failed before explicit owner-scoped unlock and passed afterward. Earlier gate-assertion failures, fixture permissions and workspace_busy runs remain documented. Backlog/actions, dependency waves, rendered sections, local links and the 170-file candidate fingerprint are checked after synchronization. [Evidence and limits](records/BRC-024-025-027.md). M2 remains open.

## 2026-11-07 — M2 closeout and initial M3 provider foundations

BRC-026/028/029/032/033 and all ten actions are verified. M2 is closed; M3 remains open with BRC-034 next. The synchronized backlog contains 36 verified tasks and 37 planned, retaining 73 tasks, 148 actions, 40 waves and all 23 requirement mappings. Final make check passed formatting, warnings-denied Clippy, locked offline all-target build, 9 unit tests, 128 integration tests, one compile-fail doctest and storage recovery/corruption checks. Six child entrypoints are invoked by parent tests. Source fingerprint, failed-attempt dispositions and qualification limits are in [the final record](records/BRC-032-033.md). New schemas match native output; the offline example's fourth request is blocked after three charged calls. [M2 acceptance](records/M2-CLOSEOUT.md).

## BRC-034 credential and egress acceptance — 2026-11-07

BRC-034 and both actions are verified. M3-W02 is complete; BRC-030/031 direct adapters are next. There are 37 verified tasks and 36 planned, preserving all 73 tasks, 148 actions, 40 dependency waves and 23 requirement mappings. Full make check passed nine unit tests, 140 integration tests, two compile-fail doctests, formatting, warnings-denied Clippy, locked offline build and storage recovery/corruption checks. A final provider-only output-limit correction passed all 36 provider-related integration tests (including 13 security tests), both doctests and repeated format/Clippy/build checks. The full-suite and final-source fingerprints and exact validation scopes are recorded separately in [BRC-034](records/BRC-034.md).

Checked-in schema/CLI parity, documentation links, task/action statuses and requirement traceability validate. Credential handling uses dummy fixture secrets only. HTTP/TLS enforcement and live providers remain BRC-030/031/035; the trusted connector contract is not an operating-system network sandbox. No external API request, commit, push or deployment occurred.


## 2026-11-07 — Native direct-provider implementation; live acceptance pending

BRC-030/031 and their four actions are implemented, not verified: 37 tasks verified, two implemented and 34 planned. Their explicitly configured real-account tool-round-trip acceptance remains unexecuted. M3-W03 remains open and BRC-035 remains planned. The adapters, CLI host configuration, bounded client-tool continuation, synthetic wire fixtures and local TLS checks are described in the [execution record](records/BRC-030-031.md) and [direct-provider contract](../docs/DIRECT_PROVIDERS.md).

Final make check exited 0 with formatting, warnings-denied all-target Clippy, locked offline all-target build, 17 unit tests, 152 integration tests, two compile-fail doctests and storage recovery/corruption checks. Nine ignored child entrypoints are parent-driven. Both complete native C++/Rust feature loops passed. Targeted direct-provider checks also pass. All checks apply to the 214-file executable-input fingerprint 838826149ba44048ba8d85bc4bceea895c19c26bf9413dfc4f65ae9e73922136.

All 73 tasks, 148 actions, 40 dependency waves and 23 requirement mappings validate, along with rendered statuses/action checkboxes, evidence references, local documentation links and event/egress/HTTP/live schema parity. The wire samples are authored synthetic fixtures, not real API recordings. No real account credential was inspected, no model API request was made, and no commit, push or deployment occurred. Local conformance cannot close the outstanding live acceptance.
