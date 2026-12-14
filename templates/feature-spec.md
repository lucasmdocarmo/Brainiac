<!--
Use this template to write down a feature or a change before work starts, so that "done" can be
checked later against requirements and not against a summary. How to fill it: copy the text below
this comment, replace every <...>, keep the headings and the column names, and delete this
comment. Leave the "Evidence IDs" column empty until the checks have run. Mark every uncertain
fact as an assumption or an open decision instead of writing it as a fact. This is the document a
person writes; the engine's own machine-readable specification is a JSON document produced by the
spec commands and described by schemas/feature-spec-v1.json.
-->

# Feature specification: <the feature in a few words>

- Status: <draft while it is being written; accepted when the requirements table is agreed>
- Project: <the repository, named explicitly; never "the current directory">
- Source snapshot: <the revision, and the digest of uncommitted changes if the tree is dirty>
- Request: <what the user asked for, in their words, with the constraints they gave>

## Problem and scope

- Behaviour to change: <what the software does today and what it must do afterwards>
- Affected users and consumers: <people, programs and interfaces that see the change>
- Supported inputs: <the inputs that must work, with their limits>
- Non-goals: <what this feature deliberately does not do>
- Compatibility constraints: <interfaces, formats and behaviour that must not change>
- Existing choices to keep: <language standard, toolchain, build system, test framework, infrastructure>
- Prohibited changes: <files, interfaces or settings that must not be touched>

## Requirements and evidence

One row per requirement. Write the acceptance check as a procedure with an expected result.

| Requirement ID | Behaviour/invariant | Acceptance check | Task IDs | Evidence IDs |
|---|---|---|---|---|
| <identifier, for example R1> | <one observable behaviour, or one property that must always hold> | <the actual procedure and its expected result> | <identifiers of the tasks that deliver it> | <filled in after the checks ran> |

## Design and risk

- Ownership and lifetime: <who creates, owns and releases the data and resources involved>
- Interfaces: <the functions, types, commands or formats that are added or changed>
- Failure and cancellation behaviour: <what happens on error and when the work is cancelled>
- Concurrency: <threads or tasks involved, shared state, and how it is protected>
- Persistence and migrations: <what is stored, and how existing data moves to the new form>
- Security: <inputs that are not trusted, privileges, secrets>
- Performance constraints: <the limits that matter, each with how it will be measured; "none" if none>
- Decision record or diagram: <link, when the design needs one>
- Assumptions and open decisions: <each uncertain fact, marked as assumption or open decision, with its effect on the implementation>

## Execution scope

This section requests a scope. It does not grant one: the grant comes from the operator.

- Read roots and write roots: <the directories the work may read, and the ones it may change>
- Allowed tool and action profiles: <the kinds of commands and edits the work needs>
- Network and dependency policy: <whether network access or new dependencies are needed, and which>
- Credentials: <references only, never values; "none" if none>
- Budgets: <limits on time, attempts and cost>
- Review and authorization boundaries: <the points where a review or an approval is required before continuing>

## Completion

- Required checks and artifacts: <the builds, tests and files that must exist and pass>
- Review dispositions: <how review findings must be resolved before the feature counts as done>
- Unsupported platforms: <where the feature is not expected to work>
- Delivery destination: <where the result goes: a patch, a branch, an exported bundle>
- Deployment: <"not part of this feature", or the separately named and authorized deployment action>
- Basis for calling it complete: <the checks and the review; an agent's summary alone is not a basis>
