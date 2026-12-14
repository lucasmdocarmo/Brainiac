# GitHub Copilot instructions

The canonical instructions for this repo are in [`AGENTS.md`](../AGENTS.md) at the repo root: read and follow
them. They hold this repo's own rules, and a BRAINIAC section that says how to verify a change.

This repo also follows **Brainiac** (rules for C++ and Rust work):

- **Git: never run any git command (read-only included), commit, push or open a PR without the
  user's explicit authorization for that specific action.**
- The Brainiac rules are in `.claude/brainiac/BRAINIAC.md`, with the language's own in `.claude/brainiac/cpp.md` and
  `.claude/brainiac/rust.md`. Where AGENTS.md says something different, AGENTS.md wins, except the Brainiac safety
  rules (secrets, git authorization, Claude API billing, publishing, installing and machine-wide state, logging of
  personal data, destructive commands).
- Skills are in `.claude/skills/<name>/SKILL.md`: read the one that matches the task before starting.
- Confirm a C++ or Rust fact with the toolchain or the reference before relying on it.
