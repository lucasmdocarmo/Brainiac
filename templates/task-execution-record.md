<!--
Use this template when you close a task of the backlog (planning/tasks.json), or when an attempt
at a task ends without closing it. One record per attempt. How to fill it: copy this file to
planning/records/BRC-NNN.md (BRC-NNN-MMM.md for tasks NNN and MMM closed together), replace every
<...>, keep the headings and the column names, and delete this comment. Run the checks first and
write the record from what was printed: never fill in a result before its command has run. A
record is not edited after it is closed; a later attempt gets a new record or a dated section at
the end. planning/records/README.md explains how records are read.
-->

# Task execution record: <task identifier and title, for example BRC-075 Install the kit from the CLI>

- Task ID and title: <BRC-nnn and the title from planning/tasks.json>
- Action IDs addressed: <the actions this attempt worked on, for example BRC-075-A01 and BRC-075-A02>
- Requirement IDs: <the requirements the task lists>
- Dependency evidence: <links to the records that verified each dependency>
- Repository and candidate identity: <the commit, plus the digest of uncommitted changes if there are any>
- Toolchain and configuration identity: <host, OS, compiler and tool versions, and the configuration used>
- Start and end time: <when the attempt started and ended, with the time zone>
- Outcome: <in_progress | implemented | verified | blocked | failed | unsupported>

## Changes and rationale

- Behaviour changed: <what the software does now that it did not do before>
- Affected files: <the files that were added or changed>
- Design decision: <the decision that shaped the change, with a link to its record if it has one>
- Scope changes: <anything done beyond or short of the task as written, and the contracts updated because of it; "none">

## Executed checks

One row per acceptance criterion of the task, then one row per further check. Fill a row only
after its command has run.

| Acceptance criterion | Command or procedure | Actual result / exit status | Evidence location |
|---|---|---|---|
| <the criterion, as the backlog words it> | <the command as typed, or the steps taken> | <what was printed, in summary, and the exit status> | <the test file, log or artifact that holds the proof> |

- Local checks: <the checks that ran on this machine>
- Remote jobs: <hosted CI or other remote runs, each marked as run or not run>
- Checks unavailable, failed or not run: <each one with its reason; none of them is reported as passing>
- Sensitive data: <confirm that logs and artifacts contain no credential and no unrelated private data>

## Review

- Reviewer context: <who or what reviewed, and what they were given>
- Candidate identity: <the digest of what was reviewed>
- Findings and dispositions: <each finding and how it was resolved>
- Validity: <confirm that a later change to the source or configuration invalidates the affected checks and the review>

## Limitations and follow-up dependencies

- Remaining uncertainty: <what the checks do not prove>
- Unsupported platforms: <hosts and configurations that were not tested>
- Blocked prerequisites: <what must happen before the rest can be done>
- Failed attempts: <links to the evidence of earlier failed attempts; they are kept, not rewritten>

## Completion decision

- Evidence for every acceptance criterion: <yes or no; if no, name the criteria without current evidence>
- Dependent tasks may start: <yes or no; yes only when the outcome is verified>
- Backlog and views: <confirm that planning/tasks.json was updated and the views were regenerated>
- Publication and deployment: <"none"; a record authorizes neither>
