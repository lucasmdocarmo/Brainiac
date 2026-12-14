---
description: >
  How to work with the kit's hooks. Never bypass a hook; investigate the failure instead.
---

# Hook Rules

## Guard Hooks

- **DON'T** work around a guard that blocked a command (rewording it, wrapping it in another shell, encoding it).
  Rationale: The guard stops commands that lose work, reach a shared resource or bill an account. A block is a
  question for the user, not an obstacle.

- **DO** tell the user what was blocked and why, and ask how they want to proceed.
  Rationale: Only the user can waive a safety rule.

## Commit Hooks

- **DON'T** skip a repo's pre-commit hooks with `--no-verify`. Ever.
  Rationale: They catch real issues (build errors, lint failures, format violations). Bypassing them pushes broken code.

- **DO** investigate and fix the root cause when a hook blocks a commit.
  Rationale: The hook is telling you something is wrong. Silencing it hides the problem.

## Hook Infrastructure

- **DON'T** edit, disable or remove hook configuration. The Claude Code hooks run automatically through
  `.claude/settings.json` (or `hooks/hooks.json` when the kit is installed as a plugin). See
  `.claude/hooks/README.md` for the full map.
  Rationale: Hooks are configured on purpose. Ad-hoc changes break the automated workflow.
