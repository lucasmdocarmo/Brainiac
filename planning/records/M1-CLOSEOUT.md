# M1 closeout and M2 admission

Accepted 2026-11-06. All 11 M1 tasks and their actions are verified. M0 remains closed. The backlog now contains 19 verified tasks and 54 planned tasks.

## Exit criteria

| Required outcome | Executed evidence |
|---|---|
| Blueprint validation and explicit target discovery | Structural and semantic validation, graph/effect/reference rejection and clean/dirty/linked-worktree discovery tests pass. [Entry](BRC-007-010.md), [semantic/snapshot](BRC-008-011.md) |
| Frozen configuration/source and isolated workspace | Immutable capture, unsafe-input rejection, original/index preservation and exclusive workspace lifecycle tests pass. [Snapshots](BRC-008-011.md), [workspaces](BRC-009-012-013.md) |
| Permitted revision-checked patch | Native CLI applies authorized replacements against exact candidate/file hashes, observes the resulting candidate and stores before/after evidence. [Actions](BRC-015-016.md) |
| Bounded real process | Native CLI runs a reviewed executable against the patched candidate; output, deadlines, cancellation and descendant termination are verified. [Actions](BRC-015-016.md) |
| Reject invalid/unauthorized actions | Expired grant, authority mismatch, unsafe paths, stale revisions, unsupported isolation and invalid command environments are refused. [Policy](BRC-009-012-013.md), [actions](BRC-015-016.md) |
| Durable evidence and recovery | Journal kill/restart checks, evidence corruption/missing checks and partial/full patch recovery pass without blind replay. [Journal](BRC-014-068.md), [actions](BRC-015-016.md) |
| Validated skill contract | Bounded manifests, content/dependency identities and inert requested tools are verified. [Skills](BRC-014-068.md) |

The final make check passed on macOS 27.0.1 arm64 / Rust 1.96.0. Its executable-input fingerprint and detailed check results are in the action record.

~~~text
M0 foundation: closed
        ↓
M1 controlled actions: closed
        ↓
M2-W01 admitted
    BRC-017 scripted reasoning backend
    BRC-021 Rust build/test adapter
    BRC-022 C++ build/test adapter
~~~

## Scope of the decision

M1 establishes controlled local primitives. It does not establish autonomous feature delivery, compiler/test adapters, model integration, review quality, deployment or performance claims.

The current command backend admits only explicitly reviewed cooperating programs under its tested macOS controls. It does not admit arbitrary Cargo build scripts, CMake commands, compiler chains or generated target executables merely because an adapter requests them. BRC-021/BRC-022 must declare their execution needs, qualify the necessary host isolation/toolchain profile and fail closed where containment is unavailable. ADR-015 records this boundary. Their implementation admission does not waive their checks.

Multi-file patches require explicit resolution when interrupted between replacements. Hard supervisor death may leave external processes; unknown outcomes continue to block dispatch until trusted reconciliation. No claim of exactly-once execution, atomic multi-file edits, hostile-code confinement, hosted-CI verification or cross-platform support is made.

M2 is admitted for implementation, with its full offline C++/Rust loop exit still unverified. BRC-017, BRC-021 and BRC-022 remain planned until started. Existing target compiler settings, language standards, Rust MSRV, build/test conventions and infrastructure remain project constraints.
