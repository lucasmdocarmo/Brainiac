# Roadmap

braniac-rust is built in phases. Each phase ends with `eng/check-kit.sh` and `eng/test-hooks.sh` passing.

| Phase | What | Status |
| --- | --- | --- |
| 1 | Kit skeleton: `BRANIAC.md`, the always-loaded rules, the guard hooks, `settings.json`, templates, maintainer docs and checks | done (0.1.0) |
| 2 | The existing Rust guides packaged and reviewed as `advanced-rust-engineering` (logs in `docs/reviews/`), the `rust-idioms` skill, and the language rules (coding style, error handling, testing, performance) | done (0.2.0) |
| 3 | Round 3 and phase 3 together: every open review item closed and every table of numbers sourced; the hot-path rule; ten new skills built from primary documentation, with the maintainer's book collection and the `low-level-dev-skills` pack as topic checklists (allocators, lock-free concurrency, async I/O and networking, compiler, codegen and build, debugging, profiling and observability, unsafe code, FFI and security, embedded and OS-level systems, data and messaging, the standard library and design patterns, code review); 11 commands and 9 agents prefixed `rust-`; the format and test-summary hooks; a final revision of every file on 2026-12-07 (sections "Final revision (2026-12-07)" in `docs/reviews/`, and `docs/reviews/kit-infrastructure.md` for everything that is not a skill, and for `rust-code-review`, written with the commands) | done (0.3.0) |
| 4 | Book-derived skills: folded into phase 3. What is left is a second pass over books only skimmed so far (each skill's `NOTICE.md` says how each book was read) | as needed |
| 5 | A starter project and a CLI (`init`, `adopt`, `upgrade`, `doctor`) | planned |

## Not carried over from braniac-dotnet

Azure (the switch, its guard, the Azure skills and commands), SOC 2, .NET MAUI, the .NET Framework rules,
the `Braniac.Dotnet` building blocks, the orchestrator, and every C#-specific skill, agent and rule.

## Needs a toolchain

Phases 1 to 4 are documents and shell scripts and need only bash. The skill examples were compiled
on the Rust Playground and, for other targets and assembly, through Compiler Explorer, without a
local toolchain (the logs in `docs/reviews/` say where and how). Building and testing a starter
project (phase 5) will need a Rust toolchain on the maintainer's machine.
