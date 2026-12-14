# Roadmap: what is built, what is next, and how the project got here

**Who this is for:** anyone deciding whether Brainiac does what they need today, and anyone
choosing what to work on next.

This page says, for the engine and for the kit, what works now, what is partly done, and what is
only planned. It then tells the project's history once, so that no other document has to. The
authoritative list of tasks is [`planning/tasks.json`](../planning/tasks.json); this page is the
readable summary, and when the two disagree the JSON is right.

## How to read the status words

| Word | Meaning |
|---|---|
| Verified | Implemented, its acceptance checks ran, and a record in `planning/records/` says what was run and what it showed |
| Implemented | The code and its local tests exist, but an acceptance check has not run yet (for example one that needs a live provider) |
| Planned | Described in the backlog. Nothing is built. A planned item is never described elsewhere as a feature |

## Today in one table

| Part | What works now | Not yet |
|---|---|---|
| Engine | The complete offline loop on a C++ or Rust repository: inspect, snapshot, isolated workspace, specification, task plan, supervised steps (patches, commands, checks), verification, independent review, completion and export, driven by a scripted reasoning backend. Provider contracts, routing, budgets, context selection, credentials and egress policy | A run driven by a live model (adapters are implemented, not verified); roles, performance workflows, deployment, packaging |
| Kit | 35 skills, 22 slash commands, 18 agents and 7 hooks for C++ and Rust, installed by copy (`eng/install-kit.sh`) or as a Claude Code plugin | Install, upgrade and health check from the `brainiac` CLI; the engine selecting kit skills |
| Engine and kit together | One repository, one version, one gate (`make check`) | The engine does not yet read the kit; the kit does not yet call the engine |

## The engine's milestones

The engine is built in milestones. A milestone closes when its exit criterion is demonstrated and
recorded.

| Milestone | Title | Status | Tasks | Exit criterion |
|---|---|---|---|---|
| M0 | Foundation contracts and feasibility | Verified, closed 2026-10-31 | 8 of 8 verified | Core language, threat model, storage durability and isolation decisions closed; a native build and a typed CLI protocol demonstrated |
| M1 | Controlled local actions | Verified, closed 2026-11-06 | 11 of 11 verified | Validate a Blueprint, inspect a target, create an isolated snapshot, apply a revision-checked patch and run a bounded process with durable evidence |
| M2 | Complete offline engineering loop | Verified, closed 2026-11-07 | 14 of 14 verified | A scripted model completes and repairs one C++ and one Rust feature with real build and test results, independent review, cancellation and restart recovery |
| M3 | Claude and GPT live backends | In progress | 4 verified, 2 implemented, 1 planned | Both provider adapters complete the same bounded feature scenarios; credentials, usage, context and failure handling pass conformance checks |
| M4 | Engineering skills, roles and broader workflows | Planned | 9 planned | Versioned skills and scoped roles drive architecture, design, proof-of-concept, defect and refactor workflows |
| M5 | Measured performance engineering | Planned | 6 planned | A declared workload runs baseline and candidate benchmarks and profiles; noisy results can be inconclusive |
| M6 | Client integrations and deployment | Planned | 8 planned | A client's existing services, CI and infrastructure are respected; deployment is exercised in an authorized disposable environment |
| M7 | Host integrations and beta hardening | Planned | 10 planned | Optional host and MCP interfaces, native packaging and adversarial recovery tests pass |

### Where M3 stands

| Task | Status | What it is |
|---|---|---|
| BRC-029 | Verified | The provider-neutral streaming and tool-call contract |
| BRC-032 | Verified | Model routing and run budgets |
| BRC-033 | Verified | Bounded context selection and instruction isolation |
| BRC-034 | Verified | Transport-owned credentials and data-egress policy |
| BRC-030 | Implemented | The GPT direct API adapter. Tested locally against recorded streams; its live acceptance run is pending |
| BRC-031 | Implemented | The Claude direct API adapter. Same state |
| BRC-035 | Planned | Live provider parity and full-loop behaviour. Does not start before BRC-030 and BRC-031 are verified |

The two adapters wait for one thing: a live smoke run, which calls a paid provider on the
operator's account. Only the operator runs it (`brainiac provider smoke`); no agent and no check in
this repository does. See [providers](engine/providers.md).

## The kit's milestone

| Task | Status | What it is |
|---|---|---|
| BRC-074 | Verified | The C++ kit, the Rust kit and the engine consolidated into this repository: one kit tree, one gate, one documentation set |
| BRC-075 | Planned, partly built | Built (ADR-028): `brainiac init`, `skills`, `skill show` and `doctor`, with the kit embedded in the binary. Still to build: `upgrade` (replace files you did not change), adoption of an old hand-copied kit, and a lock file that records the hash of every installed file |
| BRC-076 | Planned | An engine manifest for each kit skill, so `brainiac skill check` validates them and `brainiac skill select` can choose them for a task |
| BRC-077 | Planned | A provenance value for content adapted from another project, and a notices file generated from the manifests |

`brainiac init` copies and never overwrites, so it cannot yet upgrade a kit file that a newer kit
changed: that is the remaining part of BRC-075. `eng/install-kit.sh` stays as the installer for a
machine without the Rust toolchain; a test keeps its result identical to `brainiac init`.

## What to work on next

In order, with the reason:

1. **Decide on the open findings of the code review.**
   [`docs/engine/review-2026-12.md`](engine/review-2026-12.md) lists nineteen P2 findings and one
   suspected P1 that were not fixed, each with its smallest fix. They are not backlog tasks yet.
   Three matter before the first live run: V-1 (the OpenAI request may not ask for what the parser
   requires), V-4 (`provider smoke` can spend a request on a budget that cannot finish) and the
   exact `anthropicVersion` value.
2. **Close M3**: the operator runs the live smoke acceptance for BRC-030 and BRC-031, the records
   are written, and BRC-035 qualifies a full loop with a live model. Everything after M3 assumes a
   model can drive a run.
3. **BRC-075**, in parallel: it depends on nothing in M3 and replaces the shell installer.
4. **BRC-076**, then the M4 tasks that use skills (BRC-071): this is where the engine and the kit
   become one system instead of two neighbours.

How to pick a task and record its evidence is in [`planning/README.md`](../planning/README.md).

## Known limits today

- The engine's sandbox is macOS Seatbelt (`/usr/bin/sandbox-exec`), so supervised command
  execution is supported on macOS only. The code is written to compile on other Unix hosts, where
  those commands answer `unsupported_command_host`, but no check builds it there: CI builds the
  engine on macOS only.
- The executor is built for cooperating toolchains and tests. Hostile code and a process that
  escapes its process group are not defended against.
- The kit's hooks are not a sandbox: a command hidden from the parser is not blocked.
- `clang-format`, `clang-tidy` and `shellcheck` were not installed on the machine where the kit's
  checks last ran; the one hook test that needs `clang-format` is reported as skipped.
- The Git repository was created with SHA-256 object names. Check that your Git host accepts
  SHA-256 repositories before the first push.

## History

Brainiac began as three separate projects.

**The engine** started in October 2026 as a native Rust CLI for running engineering tasks under
control. Its design followed a study of existing agent tools and of a Blueprint workflow format
(the analyses are kept in [`docs/reviews/engine/`](reviews/README.md)). It reached M0 on
2026-10-31, M1 on 2026-11-06 and M2, the complete offline loop, on 2026-11-07, and then began the
provider work of M3.

**The C++ kit** started on 2026-11-25 as a kit for Claude Code, using an existing .NET kit as the
guide for its layout, safety rules and hooks; no .NET content carried over. Version 0.1.0 was the
skeleton: rules, guard hooks, templates. 0.2.0 added the C++ standards skills. 0.3.0 (2026-11-26)
packaged and reviewed the existing C++ skills and added the language rules. 0.4.0 (2026-11-30)
added thirteen skills, the hot-path rule, 11 commands, 9 agents and the format and test-summary
hooks. 0.4.1 followed on 2026-12-07.

**The Rust kit** started the same day from the same skeleton: 0.1.0 and 0.2.0 on 2026-11-25 and
2026-11-26, and 0.3.0 on 2026-12-07 with 12 skills, 11 commands and 9 agents.

In those projects the product's name was spelled "Braniac" and the kits were called `braniac-cpp`
and `braniac-rust`. The review records and the old changelogs keep that spelling, because records
are not rewritten.

**The consolidation** (December 2026, version 0.5.0) merged the three into this repository:

- one name, Brainiac, and one version for engine and kit;
- one kit tree, with shared rules, language rules scoped by file path, and one plugin;
- one set of hooks, merged by the rule "what a guard blocks is the union of both kits; what a guard
  lets through depends on the repository's language";
- a defect found and fixed on the way: without `jq`, on macOS, the guards of both kits extracted
  no command and allowed everything;
- one gate, `make check`, and this documentation, written from zero.

The design and the plan of the consolidation are in `docs/superpowers/`; the account of every file
of the three source projects is in [`consolidation-audit.md`](consolidation-audit.md); the changes
are listed in the [changelog](../CHANGELOG.md).

**Read next:** [`planning/README.md`](../planning/README.md) to work from the backlog, or
[the architecture](architecture.md) to see how the parts fit.
