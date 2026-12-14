---
name: brainiac-decomposition
description: Decompose feature specifications into dependency tasks and acceptance coverage.
---

Read the complete bound specification before dividing work. Keep operator scope, non-goals, project constraints and unresolved issues visible. If a requirement depends on an unresolved decision, return a refusal or clarification through the current contract; do not invent a decision to make the graph ready.

Assign stable task IDs to coherent changes, with explicit prerequisites, one supported role, bounded attempts/time and the role's required output. Map each mandatory requirement to implementation and each acceptance ID to a matching verification check. Tests follow the implementation they exercise; review follows checks. Include frozen mandatory checks even when their executor is currently unsupported. Such checks remain blocking at execution.

For the decimal-parser fixture, distinguish valid maximum, overflow, caller limit, empty input, nondigits and leading zeros. Cover errors without accidentally changing the public error contract. A check description is a proposed procedure, never a result.

When revising, retain stable IDs for unchanged work, explain the evidence or scope change and identify downstream dependencies. Do not delete historical artifacts, assert retained tests remain current, or manufacture completed task state. Task roles and skill instructions grant no execution authority.
