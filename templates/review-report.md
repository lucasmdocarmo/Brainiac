<!--
Use this template to report a review of one candidate: one exact state of the source and its
configuration. A review of a different state needs a new report. How to fill it: copy the text
below this comment, replace every <...>, keep the headings and the column names, and delete this
comment. Write one row per finding, with a location exact enough to open and a scenario concrete
enough to reproduce. Say what you inspected by reading and what you checked by running something,
and say what you did not review. A report is advice to whoever decides on completion; it approves
nothing by itself.
-->

# Review report: <the candidate: the change or the component that was reviewed>

- Reviewer role, identity and backend: <the role (for example "independent reviewer"), who or what reviewed, and for a model which backend>
- Candidate and configuration digest: <the digests that identify exactly what was reviewed>
- Requirements and evidence reviewed: <identifiers of the requirements, and references to the check results that were read>

## Findings

One row per finding. Write "none" in the first row if there are no findings.

| ID | Severity | Exact location | Trigger and consequence | Required correction | Disposition/evidence |
|---|---|---|---|---|---|
| <F1, F2, ...> | <blocking or nonblocking> | <file, symbol and line> | <the concrete scenario that triggers the problem, and what happens then> | <the change that resolves it> | <open, resolved or accepted, with the evidence or the reason> |

## Coverage and limitations

Write "not applicable" for a concern the candidate does not touch.

- Ownership and lifetime: <what was checked, and how>
- Error and cancellation paths: <what was checked, and how>
- Concurrency, unsafe code and FFI: <what was checked, and how>
- Compatibility: <what was checked, and how>
- Tests: <whether the tests cover the change, and what is missing>
- Performance: <what was checked; "no claim reviewed" if none>
- Integrations and deployment: <what was checked, and how>
- Inspection or execution: <which statements above come from reading the code, and which from a check that was run>
- Unreviewed scope: <files, paths and behaviours that were not reviewed>
- Unsupported tools: <checks that could not be run, and why>

## Decision

- Blocking findings: <identifiers of the findings that block completion; "none">
- Unresolved required evidence: <required checks that have no result yet; "none">
- Recommendation: <accept | accept after the blocking findings are resolved | reject>
- Authority: <confirm that the recommendation is input to the completion decision and grants nothing>
- Validity: <confirm that a later edit to the reviewed files supersedes this report>
- Human approval: <when one is required, the authenticated approver, named separately from the reviewer>
