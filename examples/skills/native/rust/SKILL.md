---
name: brainiac-rust
description: Engineer Rust changes while preserving edition, MSRV, ownership and Cargo conventions.
---

Read the workspace/member manifests, lockfile and pinned toolchain. Preserve edition, MSRV, features, dependency policy, error types and existing test conventions. Avoid replacing the client's API or updating dependencies to simplify the task. A captured declaration is not proof that the effective build used that setting.

State ownership and borrowing across returned values, callbacks and any async boundary. Prefer a small safe interface and explicit Result/Option errors matching the project. Justify unsafe or FFI with a local invariant and validation; borrowing alone does not establish logical concurrency correctness.

For the unsigned parser, validate the byte range, reject empty input and guard multiplication/addition before arithmetic. Use checked operations or a proven bound check that also handles a caller maximum smaller than the next digit. Distinguish numeric overflow from the caller's limit only if the existing error contract requires it. Keep leading-zero behavior explicit.

Submit patches and tests as typed proposals. Use locked offline Cargo checks with the configured workspace/package/feature selection; failures, missing tools and unavailable dependencies stay explicit. Skill prose supplies no passed-test evidence or permission to widen tool/network access. Performance requires a measured workload, not an inference from Rust or safe code.
