<!--
Use this template when a design choice is hard to undo or constrains later work: a storage format,
a process or threading model, an isolation mechanism, a protocol, a dependency. One decision per
record. How to fill it: copy the text below this comment, replace every <...> with your content,
keep the headings and the column names, and delete this comment. Write "none" or "not applicable"
where a field has no content; do not delete the field. In this repository a decision record is a
section of docs/decisions.md and takes the next free ADR number.
-->

# ADR <number, for example 028>: <the decision in one line, as a statement>

- Status: <proposed | accepted | superseded; for superseded, name the ADR that replaces it>
- Date: <YYYY-MM-DD the status was set>
- Requirements: <identifiers of the requirements this decision serves, for example BR-11>
- Source snapshot: <commit, and the digest of uncommitted changes if any, that the decision was made against>

## Context

- Requirement: <the concrete requirement that forces a choice now>
- Existing system: <what is already built that the decision must fit>
- Workload: <sizes, rates and usage patterns the design must handle>
- Ownership: <which component owns the data, processes and threads involved>
- Failure boundaries: <what can fail independently, and what must survive that failure>
- Constraints: <platforms, toolchains, licences, compatibility promises>
- Observed facts: <what you read in the code or saw happen, each with where you saw it>
- Measured facts: <numbers, each with the measurement that produced it>
- Assumptions: <what you believe and have not checked, each with what changes if it is wrong>

## Options

List the simplest workable option first. Add one row per alternative.

| Option | Correctness/ownership | Operational cost | Compatibility | Evidence and gaps |
|---|---|---|---|---|
| <the simple baseline> | <the contract it gives: who owns what, what stays correct> | <what it costs to build, run and maintain> | <what it limits or breaks> | <what supports it, and what is not known> |
| <an alternative> | <contract> | <cost> | <limits> | <evidence and gaps> |

## Decision and design

- Choice: <the option taken>
- Decisive mechanism: <the one property that made this option win>
- Interfaces: <the types, commands or files other components use>
- Data, process and thread ownership: <who creates, owns and releases each of them>
- Failure handling: <what happens on error, cancellation, crash and restart>
- Diagram: <a text or Mermaid diagram of the parts and the flow between them>
- Migration: <how existing data and callers move to the new design; "none" if nothing exists yet>
- Rollback or forward recovery: <how to get out if the decision proves wrong after it ships>

## Verification and revisit triggers

- Checks and experiments: <links to the tests, experiments or records that support the decision>
- Snapshot of those checks: <the exact source the checks ran against>
- Unresolved risks: <what could still go wrong>
- Who can accept each risk: <the person or the role, or the check, that may accept it>
- Revisit when: <concrete conditions that reopen this decision, for example a second writer process>
- Performance claims: <"none", or each claim with its measurement; a hypothesis is not a claim>
