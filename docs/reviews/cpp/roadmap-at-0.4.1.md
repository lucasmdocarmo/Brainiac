# Roadmap

braniac-cpp is built in phases. Each phase ends with `eng/check-kit.sh` and `eng/test-hooks.sh` passing.

| Phase | What | Status |
| --- | --- | --- |
| 1 | Kit skeleton: `BRANIAC.md`, the always-loaded rules, the guard hooks, `settings.json`, templates, maintainer docs and checks | done (0.1.0) |
| 1b | C++ standards support (C++11 to the C++26 draft): the `cpp-standards`, `cpp-coding-standards` and `cpp-modern-idioms` skills, the `cpp-standard.md` rule, and a review of outside skill sources (`docs/source-review.md`) | done (0.2.0) |
| 2 | The existing C++ skills packaged and reviewed (`advanced-cpp-engineering`, `code-reviewer-cpp`, `low-latency-hpc-engineering`, `principal-dsa-cpp`; logs in `docs/reviews/`), three new skills (`cpp-testing`, `cpp-stl`, `cpp-build-tooling`), and the language rules (coding style, error handling, testing, performance) | done (0.3.0) |
| 3 | Round 3 and Phase 3 together: every open review item closed and every number table sourced; the hot-path rule; thirteen new skills built from primary documentation, the book collection and the `low-level-dev-skills` pack (allocators, lock-free concurrency, low-latency networking, compilers and codegen, computer architecture, debugging, profiling and observability, OS and kernel tuning, security hardening, embedded and bare metal, data and messaging, templates, design and architecture); 11 commands and 9 agents prefixed `cpp-`; the format and test-summary hooks; a final revision of every file on 2026-11-30 (sections "Final revision (2026-11-30)" in `docs/reviews/`, and `docs/reviews/kit-infrastructure.md` for everything that is not a skill) | done (0.4.0) |
| 4 | Book-derived skills: folded into phase 3. What is left is a second pass over books only skimmed so far (each skill's `NOTICE.md` says how each book was read) | as needed |
| 5 | A starter project and a CLI (`init`, `adopt`, `upgrade`, `doctor`) | planned |

## Not carried over from braniac-dotnet

Azure (the switch, its guard, the Azure skills and commands), SOC 2, .NET MAUI, the .NET Framework rules,
the `Braniac.Dotnet` building blocks, the orchestrator, and every C#-specific skill, agent and rule.

## Needs a toolchain

Phases 1 to 4 are documents and shell scripts and need only bash. The skill examples were compiled
through Compiler Explorer, without a local toolchain (the logs in `docs/reviews/` say where and how).
Building and testing a starter project (phase 5) will need a C++ toolchain on the maintainer's machine.
