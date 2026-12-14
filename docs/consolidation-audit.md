# Consolidation audit: where every source file went

**Who this is for:** anyone who needs to confirm that nothing was lost when the engine, the C++
kit and the Rust kit became one repository, or who is looking for where an old file's content is
now.

This page is written by `python3 -I eng/audit-sources.py --sources DIR`, which walks the three
source trees, gives each file exactly one fate, and checks the fate against this repository (a
destination must exist; a file recorded as unchanged must have the same bytes). It was last run
on 2026-12-14 with every check passing. The source trees were read and never changed.

## The fates

| Fate | Meaning | How it is checked |
|---|---|---|
| kept | The same bytes are at the destination | Byte comparison |
| adapted | The destination exists and differs: the product's name, paths that moved, a `paths:` header | The destination exists; the number of changed lines is shown |
| merged | Combined with the other kit's file of the same role into one destination | The destination exists; the hook and structure tests cover the content |
| rewritten | A document replaced by new documents | The destinations exist |
| record | Copied unchanged into `docs/reviews/` | Byte comparison |
| replaced | Superseded by a destination that does the same job | The destination exists |

## Totals

| Source tree | Files | Kept | Adapted | Merged | Rewritten | Record | Replaced |
|---|---|---|---|---|---|---|---|
| The engine (`Brainiac`) | 288 | 223 | 18 | 0 | 42 | 4 | 1 |
| The C++ kit (`braniac-cpp`) | 346 | 182 | 103 | 30 | 3 | 26 | 2 |
| The Rust kit (`braniac-rust`) | 209 | 69 | 89 | 30 | 3 | 16 | 2 |

843 source files, each with one fate.

## The engine (`Brainiac`)

### Folders carried over file by file

| Source folder | Files | Kept | Adapted | Record | Lines changed | Destination |
|---|---|---|---|---|---|---|
| `examples/blueprints/` | 6 | 6 | 0 | 0 | 0 | `examples/blueprints/` |
| `examples/checks/` | 5 | 5 | 0 | 0 | 0 | `examples/checks/` |
| `examples/context/` | 1 | 1 | 0 | 0 | 0 | `examples/context/` |
| `examples/control/` | 4 | 4 | 0 | 0 | 0 | `examples/control/` |
| `examples/governance/` | 6 | 6 | 0 | 0 | 0 | `examples/governance/` |
| `examples/host_probe/` | 2 | 2 | 0 | 0 | 0 | `examples/host_probe/` |
| `examples/plans/` | 1 | 1 | 0 | 0 | 0 | `examples/plans/` |
| `examples/policies/` | 1 | 1 | 0 | 0 | 0 | `examples/policies/` |
| `examples/protocol/` | 1 | 1 | 0 | 0 | 0 | `examples/protocol/` |
| `examples/providers/` | 18 | 18 | 0 | 0 | 0 | `examples/providers/` |
| `examples/reasoning/` | 18 | 18 | 0 | 0 | 0 | `examples/reasoning/` |
| `examples/skills/` | 13 | 13 | 0 | 0 | 0 | `examples/skills/` |
| `examples/specifications/` | 5 | 5 | 0 | 0 | 0 | `examples/specifications/` |
| `examples/supervisor/` | 9 | 9 | 0 | 0 | 0 | `examples/supervisor/` |
| `examples/targets/` | 8 | 8 | 0 | 0 | 0 | `examples/targets/` |
| `examples/task-plans/` | 3 | 3 | 0 | 0 | 0 | `examples/task-plans/` |
| `examples/workflows/` | 1 | 1 | 0 | 0 | 0 | `examples/workflows/` |
| `planning/records/` | 24 | 24 | 0 | 0 | 0 | `planning/records/` |
| `schemas/` | 27 | 27 | 0 | 0 | 0 | `schemas/` |
| `src/` | 31 | 23 | 8 | 0 | 217 | `src/` |
| `src/feature_spec/` | 1 | 1 | 0 | 0 | 0 | `src/feature_spec/` |
| `src/protocol/` | 2 | 2 | 0 | 0 | 0 | `src/protocol/` |
| `src/provider/` | 9 | 9 | 0 | 0 | 0 | `src/provider/` |
| `src/skills/` | 1 | 1 | 0 | 0 | 0 | `src/skills/` |
| `src/supervisor/` | 4 | 3 | 1 | 0 | 17 | `src/supervisor/` |
| `src/task_plan/` | 1 | 1 | 0 | 0 | 0 | `src/task_plan/` |
| `tests/` | 21 | 17 | 4 | 0 | 274 | `tests/` |
| `tests/fixtures/` | 5 | 5 | 0 | 0 | 0 | `tests/fixtures/` |
| `tests/support/` | 5 | 5 | 0 | 0 | 0 | `tests/support/` |

### Files with their own entry

| Source file | Fate | Destination | Note |
|---|---|---|---|
| `.gitattributes` | kept | `.gitattributes` |  |
| `.gitignore` | adapted | `.gitignore` | 5 lines changed. one line added for the consolidation's working folder and one comment corrected |
| `AGENTS.md` | rewritten | `AGENTS.md` |  |
| `CONTINUE_WORK.md` | record | `docs/reviews/engine/handover-2026-11.md`, `docs/roadmap.md`, `docs/engine/README.md` | a hand-over note: what it explained is in the engine documents, what it tracked is in planning/tasks.json |
| `Cargo.lock` | adapted | `Cargo.lock` | 2 lines changed. the brainiac package entry follows the version |
| `Cargo.toml` | adapted | `Cargo.toml` | 6 lines changed. version 0.1.0 became 0.5.0; libc is declared for every Unix target (review fix F-8) |
| `Makefile` | adapted | `Makefile` | 18 lines changed. the engine's five commands are now `check-engine`; `check-kit` and `check` were added |
| `README.md` | rewritten | `README.md` |  |
| `rust-toolchain.toml` | kept | `rust-toolchain.toml` |  |
| `.github/workflows/native.yml` | replaced | `.github/workflows/check.yml` | one workflow: the gate on macOS, the kit half on Linux |
| `docs/ARCHITECTURE.md` | rewritten | `docs/architecture.md` |  |
| `docs/AUTHORITY.md` | rewritten | `docs/engine/authority-and-policy.md` |  |
| `docs/BLUEPRINT_INTEGRATION.md` | record | `docs/reviews/engine/blueprint-integration.md` |  |
| `docs/COMPLETION_AND_EXPORT.md` | rewritten | `docs/engine/supervision-and-completion.md` |  |
| `docs/DECISIONS.md` | rewritten | `docs/decisions.md` |  |
| `docs/DIRECT_PROVIDERS.md` | rewritten | `docs/engine/providers.md` |  |
| `docs/ENGINEERING_STANDARDS.md` | rewritten | `docs/engine/engineering-standards.md` |  |
| `docs/EXECUTION_PLAN.md` | rewritten | `docs/roadmap.md`, `planning/README.md` |  |
| `docs/FEATURE_SPECIFICATIONS.md` | rewritten | `docs/engine/planning.md` |  |
| `docs/FEATURE_TASKS.md` | rewritten | `planning/tasks.json`, `planning/VALIDATION.md` |  |
| `docs/LOCAL_ACTIONS.md` | rewritten | `docs/engine/actions-and-checks.md` |  |
| `docs/NATIVE_SKILLS.md` | rewritten | `docs/engine/skills-and-agents.md` |  |
| `docs/PRODUCT_REQUIREMENTS.md` | rewritten | `docs/requirements.md` |  |
| `docs/PROJECT_CHECKS.md` | rewritten | `docs/engine/actions-and-checks.md` |  |
| `docs/PROVIDER_INTEGRATION.md` | rewritten | `docs/engine/providers.md` |  |
| `docs/PROVIDER_RUNTIME.md` | rewritten | `docs/engine/providers.md`, `docs/engine/planning.md` |  |
| `docs/PROVIDER_SECURITY.md` | rewritten | `docs/engine/providers.md`, `docs/engine/authority-and-policy.md` |  |
| `docs/REPAIR_REVIEW_CANCELLATION.md` | rewritten | `docs/engine/supervision-and-completion.md` |  |
| `docs/SCRIPTED_REASONING.md` | rewritten | `docs/engine/planning.md` |  |
| `docs/SKILLS_AND_AGENTS.md` | rewritten | `docs/engine/skills-and-agents.md` |  |
| `docs/SOURCE_ANALYSIS.md` | record | `docs/reviews/engine/source-analysis.md` |  |
| `docs/TASK_PLANNING.md` | rewritten | `docs/engine/planning.md` |  |
| `docs/VERIFICATION_AND_SKILL_SELECTION.md` | rewritten | `docs/engine/actions-and-checks.md`, `docs/engine/skills-and-agents.md` |  |
| `docs/WORKFLOW_SUPERVISOR.md` | rewritten | `docs/engine/supervision-and-completion.md` |  |
| `examples/README.md` | rewritten | `examples/README.md` |  |
| `examples/storage_probe.rs` | kept | `examples/storage_probe.rs` |  |
| `examples/context/README.md` | rewritten | `examples/context/README.md` |  |
| `examples/governance/README.md` | rewritten | `examples/governance/README.md` |  |
| `examples/providers/README.md` | rewritten | `examples/providers/README.md` |  |
| `examples/providers/wire/README.md` | rewritten | `examples/providers/wire/README.md` |  |
| `examples/reasoning/README.md` | rewritten | `examples/reasoning/README.md` |  |
| `examples/specifications/README.md` | rewritten | `examples/specifications/README.md` |  |
| `examples/supervisor/README.md` | rewritten | `examples/supervisor/README.md` |  |
| `examples/task-plans/README.md` | rewritten | `examples/task-plans/README.md` |  |
| `planning/EXECUTION_ORDER.md` | rewritten | `planning/EXECUTION_ORDER.md` | generated from tasks.json |
| `planning/TRACEABILITY.md` | rewritten | `planning/TRACEABILITY.md` | generated from tasks.json |
| `planning/VALIDATION.md` | record | `docs/reviews/engine/validation-at-revision-2.md`, `planning/VALIDATION.md` | the view is now generated from tasks.json; the hand-written one is kept as a record |
| `planning/tasks.json` | adapted | `planning/tasks.json` | 215 lines changed. milestone K1, requirement BR-24 and tasks BRC-074 to BRC-077 added; revision 3 |
| `templates/architecture-decision.md` | rewritten | `templates/architecture-decision.md` |  |
| `templates/benchmark-report.md` | rewritten | `templates/benchmark-report.md` |  |
| `templates/deployment-plan.md` | rewritten | `templates/deployment-plan.md` |  |
| `templates/feature-spec.md` | rewritten | `templates/feature-spec.md` |  |
| `templates/poc-report.md` | rewritten | `templates/poc-report.md` |  |
| `templates/review-report.md` | rewritten | `templates/review-report.md` |  |
| `templates/task-execution-record.md` | rewritten | `templates/task-execution-record.md` |  |

## The C++ kit (`braniac-cpp`)

### Folders carried over file by file

| Source folder | Files | Kept | Adapted | Record | Lines changed | Destination |
|---|---|---|---|---|---|---|
| `docs/reviews/` | 23 | 0 | 0 | 23 | 0 | `docs/reviews/cpp/` |
| `kit/.claude/agents/` | 9 | 0 | 9 | 0 | 48 | `kit/.claude/agents/` |
| `kit/.claude/commands/` | 11 | 1 | 10 | 0 | 88 | `kit/.claude/commands/` |
| `kit/.claude/skills/advanced-cpp-engineering/` | 33 | 29 | 4 | 0 | 16 | `kit/.claude/skills/advanced-cpp-engineering/` |
| `kit/.claude/skills/code-reviewer-cpp/` | 22 | 18 | 4 | 0 | 14 | `kit/.claude/skills/code-reviewer-cpp/` |
| `kit/.claude/skills/cpp-build-tooling/` | 8 | 4 | 4 | 0 | 12 | `kit/.claude/skills/cpp-build-tooling/` |
| `kit/.claude/skills/cpp-coding-standards/` | 2 | 0 | 2 | 0 | 6 | `kit/.claude/skills/cpp-coding-standards/` |
| `kit/.claude/skills/cpp-compilers-codegen/` | 8 | 5 | 3 | 0 | 8 | `kit/.claude/skills/cpp-compilers-codegen/` |
| `kit/.claude/skills/cpp-computer-architecture/` | 9 | 5 | 4 | 0 | 10 | `kit/.claude/skills/cpp-computer-architecture/` |
| `kit/.claude/skills/cpp-data-messaging/` | 13 | 7 | 6 | 0 | 12 | `kit/.claude/skills/cpp-data-messaging/` |
| `kit/.claude/skills/cpp-debugging/` | 10 | 8 | 2 | 0 | 6 | `kit/.claude/skills/cpp-debugging/` |
| `kit/.claude/skills/cpp-design-architecture/` | 12 | 2 | 10 | 0 | 48 | `kit/.claude/skills/cpp-design-architecture/` |
| `kit/.claude/skills/cpp-embedded-baremetal/` | 9 | 6 | 3 | 0 | 10 | `kit/.claude/skills/cpp-embedded-baremetal/` |
| `kit/.claude/skills/cpp-lock-free-concurrency/` | 11 | 7 | 4 | 0 | 8 | `kit/.claude/skills/cpp-lock-free-concurrency/` |
| `kit/.claude/skills/cpp-low-latency-networking/` | 10 | 9 | 1 | 0 | 2 | `kit/.claude/skills/cpp-low-latency-networking/` |
| `kit/.claude/skills/cpp-memory-allocators/` | 9 | 8 | 1 | 0 | 2 | `kit/.claude/skills/cpp-memory-allocators/` |
| `kit/.claude/skills/cpp-modern-idioms/` | 2 | 0 | 2 | 0 | 8 | `kit/.claude/skills/cpp-modern-idioms/` |
| `kit/.claude/skills/cpp-os-kernel-tuning/` | 11 | 9 | 2 | 0 | 4 | `kit/.claude/skills/cpp-os-kernel-tuning/` |
| `kit/.claude/skills/cpp-profiling-observability/` | 10 | 7 | 3 | 0 | 6 | `kit/.claude/skills/cpp-profiling-observability/` |
| `kit/.claude/skills/cpp-security-hardening/` | 12 | 1 | 11 | 0 | 56 | `kit/.claude/skills/cpp-security-hardening/` |
| `kit/.claude/skills/cpp-standards/` | 7 | 6 | 1 | 0 | 2 | `kit/.claude/skills/cpp-standards/` |
| `kit/.claude/skills/cpp-stl/` | 7 | 6 | 1 | 0 | 2 | `kit/.claude/skills/cpp-stl/` |
| `kit/.claude/skills/cpp-templates-generic-programming/` | 10 | 5 | 5 | 0 | 14 | `kit/.claude/skills/cpp-templates-generic-programming/` |
| `kit/.claude/skills/cpp-testing/` | 7 | 5 | 2 | 0 | 6 | `kit/.claude/skills/cpp-testing/` |
| `kit/.claude/skills/low-latency-hpc-engineering/` | 31 | 30 | 1 | 0 | 2 | `kit/.claude/skills/low-latency-hpc-engineering/` |
| `kit/.claude/skills/principal-dsa-cpp/` | 5 | 4 | 1 | 0 | 2 | `kit/.claude/skills/principal-dsa-cpp/` |

### Files with their own entry

| Source file | Fate | Destination | Note |
|---|---|---|---|
| `.gitignore` | replaced | `.gitignore` |  |
| `AGENTS.md` | rewritten | `AGENTS.md`, `docs/kit/authoring.md`, `docs/guides/maintain.md` |  |
| `CHANGELOG.md` | record | `docs/reviews/cpp/changelog-to-0.4.1.md`, `CHANGELOG.md` |  |
| `CLAUDE.md` | rewritten | `CLAUDE.md` |  |
| `README.md` | rewritten | `README.md`, `docs/kit/overview.md`, `docs/guides/use-the-kit.md` |  |
| `THIRD-PARTY-NOTICES.md` | merged | `THIRD-PARTY-NOTICES.md` | every source and licence of both files is kept |
| `braniac-cpp.json` | replaced | `Cargo.toml`, `kit/manifest.json` | it marked the repository and held the version |
| `docs/roadmap.md` | record | `docs/reviews/cpp/roadmap-at-0.4.1.md`, `docs/roadmap.md` |  |
| `docs/source-review.md` | record | `docs/reviews/cpp/source-review.md` |  |
| `eng/check-kit.sh` | merged | `eng/check-kit.sh` | one script for the whole kit; every case of both suites is kept |
| `eng/test-hooks.sh` | merged | `eng/test-hooks.sh` | one script for the whole kit; every case of both suites is kept |
| `kit/AGENTS.md.template` | merged | `kit/templates/AGENTS.md.template`, `kit/templates/cpp/verify.md` | one template with placeholders; the language's text is in kit/templates/cpp/ |
| `kit/AGENTS.section.md.template` | merged | `kit/templates/AGENTS.section.md.template`, `kit/templates/cpp/verify.md` | one template with placeholders; the language's text is in kit/templates/cpp/ |
| `kit/CLAUDE.md.template` | merged | `kit/templates/CLAUDE.md.template`, `kit/templates/cpp/verify.md` | one template with placeholders; the language's text is in kit/templates/cpp/ |
| `kit/.claude/settings.json` | merged | `kit/.claude/settings.json` |  |
| `kit/.claude/.claude-plugin/plugin.json` | merged | `kit/.claude/.claude-plugin/plugin.json` |  |
| `kit/.claude/braniac/BRANIAC.md` | merged | `kit/.claude/brainiac/BRAINIAC.md`, `kit/.claude/brainiac/cpp.md` | what both kits said is in BRAINIAC.md; the language's own sections are in the language file |
| `kit/.claude/fixes/INDEX.md` | merged | `kit/.claude/fixes/INDEX.md` |  |
| `kit/.claude/fixes/TEMPLATE.md` | merged | `kit/.claude/fixes/TEMPLATE.md` |  |
| `kit/.claude/hooks/README.md` | merged | `kit/.claude/hooks/README.md` | one file for both languages, merged with the Rust kit's |
| `kit/.claude/hooks/claude-billing-guard.sh` | merged | `kit/.claude/hooks/claude-billing-guard.sh` | one file for both languages, merged with the Rust kit's |
| `kit/.claude/hooks/hooks.json` | merged | `kit/.claude/hooks/hooks.json` | one file for both languages, merged with the Rust kit's |
| `kit/.claude/hooks/inject-compact-context.sh` | merged | `kit/.claude/hooks/session-context.sh` | also runs at session start in plugin mode |
| `kit/.claude/hooks/post-edit-format.sh` | merged | `kit/.claude/hooks/post-edit-format.sh` | one file for both languages, merged with the Rust kit's |
| `kit/.claude/hooks/post-test-summary.sh` | merged | `kit/.claude/hooks/post-test-summary.sh` | one file for both languages, merged with the Rust kit's |
| `kit/.claude/hooks/pre-bash-guard.sh` | merged | `kit/.claude/hooks/pre-bash-guard.sh` | one file for both languages, merged with the Rust kit's |
| `kit/.claude/hooks/pre-edit-format-snapshot.sh` | merged | `kit/.claude/hooks/pre-edit-format-snapshot.sh` | one file for both languages, merged with the Rust kit's |
| `kit/.claude/hooks/protect-sensitive-files.sh` | merged | `kit/.claude/hooks/protect-sensitive-files.sh` | one file for both languages, merged with the Rust kit's |
| `kit/.claude/hooks/lib/format-state.sh` | merged | `kit/.claude/hooks/lib/format-state.sh` | one file for both languages, merged with the Rust kit's |
| `kit/.claude/hooks/lib/hook-input.sh` | merged | `kit/.claude/hooks/lib/hook-input.sh` | one file for both languages, merged with the Rust kit's |
| `kit/.claude/knowledge/decisions/007-command-word-guard.md` | merged | `kit/.claude/knowledge/decisions/007-command-word-guard.md` |  |
| `kit/.claude/knowledge/decisions/template.md` | merged | `kit/.claude/knowledge/decisions/template.md` |  |
| `kit/.claude/rules/00-braniac.md` | merged | `kit/.claude/rules/00-brainiac.md` | one shared rule for C++ and Rust |
| `kit/.claude/rules/agents.md` | merged | `kit/.claude/rules/agents.md` | one shared rule for C++ and Rust |
| `kit/.claude/rules/coding-style.md` | adapted | `kit/.claude/rules/cpp/coding-style.md` | 8 lines changed. now loaded by file path (`paths:` header) |
| `kit/.claude/rules/cpp-standard.md` | adapted | `kit/.claude/rules/cpp/cpp-standard.md` | 6 lines changed. now loaded by file path (`paths:` header) |
| `kit/.claude/rules/error-handling.md` | adapted | `kit/.claude/rules/cpp/error-handling.md` | 8 lines changed. now loaded by file path (`paths:` header) |
| `kit/.claude/rules/git-workflow.md` | merged | `kit/.claude/rules/git-workflow.md` | one shared rule for C++ and Rust |
| `kit/.claude/rules/hooks.md` | merged | `kit/.claude/rules/hooks.md` | one shared rule for C++ and Rust |
| `kit/.claude/rules/hot-path.md` | adapted | `kit/.claude/rules/cpp/hot-path.md` | 6 lines changed. now loaded by file path (`paths:` header) |
| `kit/.claude/rules/performance.md` | adapted | `kit/.claude/rules/cpp/performance.md` | 6 lines changed. now loaded by file path (`paths:` header) |
| `kit/.claude/rules/security.md` | adapted | `kit/.claude/rules/cpp/security.md` | 8 lines changed. now loaded by file path (`paths:` header) |
| `kit/.claude/rules/testing.md` | adapted | `kit/.claude/rules/cpp/testing.md` | 10 lines changed. now loaded by file path (`paths:` header) |
| `kit/repo/.cursor/rules/braniac-cpp.mdc` | merged | `kit/repo/.cursor/rules/brainiac.mdc` |  |
| `kit/repo/.github/copilot-instructions.md` | merged | `kit/repo/.github/copilot-instructions.md` |  |

## The Rust kit (`braniac-rust`)

### Folders carried over file by file

| Source folder | Files | Kept | Adapted | Record | Lines changed | Destination |
|---|---|---|---|---|---|---|
| `docs/reviews/` | 14 | 0 | 0 | 14 | 0 | `docs/reviews/rust/` |
| `kit/.claude/agents/` | 9 | 0 | 9 | 0 | 42 | `kit/.claude/agents/` |
| `kit/.claude/commands/` | 11 | 1 | 10 | 0 | 78 | `kit/.claude/commands/` |
| `kit/.claude/skills/advanced-rust-engineering/` | 18 | 6 | 12 | 0 | 56 | `kit/.claude/skills/advanced-rust-engineering/` |
| `kit/.claude/skills/rust-async-io-networking/` | 11 | 9 | 2 | 0 | 8 | `kit/.claude/skills/rust-async-io-networking/` |
| `kit/.claude/skills/rust-code-review/` | 2 | 1 | 1 | 0 | 42 | `kit/.claude/skills/rust-code-review/` |
| `kit/.claude/skills/rust-compiler-codegen-build/` | 11 | 5 | 6 | 0 | 28 | `kit/.claude/skills/rust-compiler-codegen-build/` |
| `kit/.claude/skills/rust-data-messaging/` | 15 | 13 | 2 | 0 | 6 | `kit/.claude/skills/rust-data-messaging/` |
| `kit/.claude/skills/rust-debugging-profiling-observability/` | 10 | 5 | 5 | 0 | 14 | `kit/.claude/skills/rust-debugging-profiling-observability/` |
| `kit/.claude/skills/rust-design-patterns-std/` | 13 | 2 | 11 | 0 | 40 | `kit/.claude/skills/rust-design-patterns-std/` |
| `kit/.claude/skills/rust-embedded-os-systems/` | 12 | 10 | 2 | 0 | 8 | `kit/.claude/skills/rust-embedded-os-systems/` |
| `kit/.claude/skills/rust-idioms/` | 7 | 0 | 7 | 0 | 32 | `kit/.claude/skills/rust-idioms/` |
| `kit/.claude/skills/rust-lock-free-concurrency/` | 10 | 5 | 5 | 0 | 14 | `kit/.claude/skills/rust-lock-free-concurrency/` |
| `kit/.claude/skills/rust-memory-allocators/` | 10 | 5 | 5 | 0 | 18 | `kit/.claude/skills/rust-memory-allocators/` |
| `kit/.claude/skills/rust-unsafe-ffi-security/` | 12 | 6 | 6 | 0 | 36 | `kit/.claude/skills/rust-unsafe-ffi-security/` |

### Files with their own entry

| Source file | Fate | Destination | Note |
|---|---|---|---|
| `.gitignore` | replaced | `.gitignore` |  |
| `AGENTS.md` | rewritten | `AGENTS.md`, `docs/kit/authoring.md`, `docs/guides/maintain.md` |  |
| `CHANGELOG.md` | record | `docs/reviews/rust/changelog-to-0.3.0.md`, `CHANGELOG.md` |  |
| `CLAUDE.md` | rewritten | `CLAUDE.md` |  |
| `README.md` | rewritten | `README.md`, `docs/kit/overview.md`, `docs/guides/use-the-kit.md` |  |
| `THIRD-PARTY-NOTICES.md` | merged | `THIRD-PARTY-NOTICES.md` | every source and licence of both files is kept |
| `braniac-rust.json` | replaced | `Cargo.toml`, `kit/manifest.json` | it marked the repository and held the version |
| `docs/roadmap.md` | record | `docs/reviews/rust/roadmap-at-0.3.0.md`, `docs/roadmap.md` |  |
| `eng/check-kit.sh` | merged | `eng/check-kit.sh` | one script for the whole kit; every case of both suites is kept |
| `eng/test-hooks.sh` | merged | `eng/test-hooks.sh` | one script for the whole kit; every case of both suites is kept |
| `kit/AGENTS.md.template` | merged | `kit/templates/AGENTS.md.template`, `kit/templates/rust/verify.md` | one template with placeholders; the language's text is in kit/templates/rust/ |
| `kit/AGENTS.section.md.template` | merged | `kit/templates/AGENTS.section.md.template`, `kit/templates/rust/verify.md` | one template with placeholders; the language's text is in kit/templates/rust/ |
| `kit/CLAUDE.md.template` | merged | `kit/templates/CLAUDE.md.template`, `kit/templates/rust/verify.md` | one template with placeholders; the language's text is in kit/templates/rust/ |
| `kit/.claude/settings.json` | merged | `kit/.claude/settings.json` |  |
| `kit/.claude/.claude-plugin/plugin.json` | merged | `kit/.claude/.claude-plugin/plugin.json` |  |
| `kit/.claude/braniac/BRANIAC.md` | merged | `kit/.claude/brainiac/BRAINIAC.md`, `kit/.claude/brainiac/rust.md` | what both kits said is in BRAINIAC.md; the language's own sections are in the language file |
| `kit/.claude/fixes/INDEX.md` | merged | `kit/.claude/fixes/INDEX.md` |  |
| `kit/.claude/fixes/TEMPLATE.md` | merged | `kit/.claude/fixes/TEMPLATE.md` |  |
| `kit/.claude/hooks/README.md` | merged | `kit/.claude/hooks/README.md` | one file for both languages, merged with the C++ kit's |
| `kit/.claude/hooks/claude-billing-guard.sh` | merged | `kit/.claude/hooks/claude-billing-guard.sh` | one file for both languages, merged with the C++ kit's |
| `kit/.claude/hooks/hooks.json` | merged | `kit/.claude/hooks/hooks.json` | one file for both languages, merged with the C++ kit's |
| `kit/.claude/hooks/inject-compact-context.sh` | merged | `kit/.claude/hooks/session-context.sh` | also runs at session start in plugin mode |
| `kit/.claude/hooks/post-edit-format.sh` | merged | `kit/.claude/hooks/post-edit-format.sh` | one file for both languages, merged with the C++ kit's |
| `kit/.claude/hooks/post-test-summary.sh` | merged | `kit/.claude/hooks/post-test-summary.sh` | one file for both languages, merged with the C++ kit's |
| `kit/.claude/hooks/pre-bash-guard.sh` | merged | `kit/.claude/hooks/pre-bash-guard.sh` | one file for both languages, merged with the C++ kit's |
| `kit/.claude/hooks/pre-edit-format-snapshot.sh` | merged | `kit/.claude/hooks/pre-edit-format-snapshot.sh` | one file for both languages, merged with the C++ kit's |
| `kit/.claude/hooks/protect-sensitive-files.sh` | merged | `kit/.claude/hooks/protect-sensitive-files.sh` | one file for both languages, merged with the C++ kit's |
| `kit/.claude/hooks/lib/crate-edition.sh` | kept | `kit/.claude/hooks/lib/crate-edition.sh` |  |
| `kit/.claude/hooks/lib/format-state.sh` | merged | `kit/.claude/hooks/lib/format-state.sh` | one file for both languages, merged with the C++ kit's |
| `kit/.claude/hooks/lib/hook-input.sh` | merged | `kit/.claude/hooks/lib/hook-input.sh` | one file for both languages, merged with the C++ kit's |
| `kit/.claude/knowledge/decisions/007-command-word-guard.md` | merged | `kit/.claude/knowledge/decisions/007-command-word-guard.md` |  |
| `kit/.claude/knowledge/decisions/template.md` | merged | `kit/.claude/knowledge/decisions/template.md` |  |
| `kit/.claude/rules/00-braniac.md` | merged | `kit/.claude/rules/00-brainiac.md` | one shared rule for C++ and Rust |
| `kit/.claude/rules/agents.md` | merged | `kit/.claude/rules/agents.md` | one shared rule for C++ and Rust |
| `kit/.claude/rules/coding-style.md` | adapted | `kit/.claude/rules/rust/coding-style.md` | 8 lines changed. now loaded by file path (`paths:` header) |
| `kit/.claude/rules/error-handling.md` | adapted | `kit/.claude/rules/rust/error-handling.md` | 8 lines changed. now loaded by file path (`paths:` header) |
| `kit/.claude/rules/git-workflow.md` | merged | `kit/.claude/rules/git-workflow.md` | one shared rule for C++ and Rust |
| `kit/.claude/rules/hooks.md` | merged | `kit/.claude/rules/hooks.md` | one shared rule for C++ and Rust |
| `kit/.claude/rules/hot-path.md` | adapted | `kit/.claude/rules/rust/hot-path.md` | 6 lines changed. now loaded by file path (`paths:` header) |
| `kit/.claude/rules/performance.md` | adapted | `kit/.claude/rules/rust/performance.md` | 8 lines changed. now loaded by file path (`paths:` header) |
| `kit/.claude/rules/security.md` | adapted | `kit/.claude/rules/rust/security.md` | 6 lines changed. now loaded by file path (`paths:` header) |
| `kit/.claude/rules/testing.md` | adapted | `kit/.claude/rules/rust/testing.md` | 10 lines changed. now loaded by file path (`paths:` header) |
| `kit/repo/.cursor/rules/braniac-rust.mdc` | merged | `kit/repo/.cursor/rules/brainiac.mdc` |  |
| `kit/repo/.github/copilot-instructions.md` | merged | `kit/repo/.github/copilot-instructions.md` |  |

## What the adapted lines are

An adapted skill, command or agent file differs from its source in the product's name (the kits
spelled it without the first "i"), in paths that moved (`.claude/brainiac/BRAINIAC.md`, the
language file beside it, `.claude/rules/cpp/` and `.claude/rules/rust/`, `docs/reviews/cpp/` and
`docs/reviews/rust/`), and in the plugin's name in command prefixes. The technical content of
the skills was not edited.

**Read next:** [the roadmap](roadmap.md) for the history in prose, and
[the changelog](../CHANGELOG.md) for what changed for a user.
