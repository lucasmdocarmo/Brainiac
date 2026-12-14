---
description: >
  When to use a subagent, which model tier to ask for, and loading the matching skill
  before starting work in a C++ or Rust project.
---

# Agent & Tool Usage Rules

## Read Narrowly

- **DO** find a symbol with Grep or Glob and read only the lines you need.
  Rationale: Reading whole files to find one function wastes the context window.

- **DO** trust the compiler over a guess: when unsure whether code is correct, build it and read the diagnostics.
  Rationale: The toolchain's answer is authoritative; a recollection is not.

## Subagent Routing

- **DO** use a subagent when a command asks for one, or when the work is large, independent and you only need its conclusion.
  Rationale: A subagent starts with an empty context and can cost as much as a fresh session.

- **DO** assign one task per subagent.
  Rationale: Mixed-task subagents produce unfocused results that are harder to review.

- **DON'T** use a subagent for anything a handful of file reads answers. Work directly.
  Rationale: The overhead is not worth it.

## Model Selection

- **DO** use Sonnet for routine tasks: formatting, simple refactors, test generation, boilerplate.
  Rationale: Sonnet is faster and cheaper for well-defined, low-ambiguity work.

- **DO** use Opus for architecture decisions, design reviews, concurrency and memory-safety analysis.
  Rationale: Opus handles nuance, trade-offs and large context better for high-stakes decisions.

- **DO** escalate to Fable for the highest-stakes work: architecture of long-lived systems, or problems that resisted an Opus pass.
  Rationale: Fable is the frontier tier above Opus. Reserve it for decisions where a mistake is very expensive.

- **DO** use model aliases (`fable`, `opus`, `sonnet`, `haiku`) in agent frontmatter and configs, never pinned version IDs.
  Rationale: Aliases track the latest version of each tier; pinned IDs rot when new versions ship.

## Skill Loading

- **DO** load the relevant skill before starting work (`.claude/skills/<name>/SKILL.md`).
  Rationale: Skills carry verified patterns and anti-patterns that prevent common mistakes.

- **DON'T** state a language or toolchain fact from memory when a skill or the toolchain can confirm it.
  Rationale: C++ and Rust both have many rules that are easy to misremember; a wrong one costs more than the lookup.
