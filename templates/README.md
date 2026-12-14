# Templates

**Who this is for:** An engineer or a coding agent who has to write one of the project's standard
documents: a decision record, a task record, a review report, a feature specification, a proof of
concept report, a benchmark report or a deployment plan.

This folder holds seven blank forms. Each one lists the facts that a document of its kind must
state, with one line of instruction per fact. After reading this page you can choose the right
template, fill it in, and know where the finished document goes.

## Terms

| Term | Meaning |
|---|---|
| Template | A Markdown file in this folder with headings, field names and placeholders. You copy it; you do not edit it in place. |
| Placeholder | Text in angle brackets, such as `<the commit the checks ran against>`. It tells you what to write there. You replace it, brackets included. |
| Field | One line of a template: a name, a colon and a placeholder. |
| Candidate | The exact state of the source that a check or a review applies to, identified by a commit and, if there are uncommitted changes, a digest of them. |
| Digest | A hash value (SHA-256 in this project) that identifies a file or a set of files. |
| Backlog | The file [../planning/tasks.json](../planning/tasks.json), which lists the project's tasks. |
| Evidence record | A filled-in task execution record, kept under [../planning/records/](../planning/records/README.md). |

## Why templates

A report written from memory leaves out what its author did not think of: the commit the checks
ran against, the check that could not run, the platform that was not tested. The reader then
cannot tell "not a problem" from "not looked at". A template turns each of those facts into a
field that must be answered, even if the answer is "none" or "not measured".

The templates are forms for people and coding agents. No program reads them: the engine does not
parse them, and nothing in `src/` or `eng/` depends on their wording. Documents that the engine
itself reads and writes are JSON, described by the files in `schemas/`.

## The seven templates

| Template | Use it when | The finished document goes |
|---|---|---|
| [architecture-decision.md](architecture-decision.md) | A design choice is hard to undo or constrains later work. | Into [../docs/decisions.md](../docs/decisions.md), as a new section with the next free ADR number. |
| [task-execution-record.md](task-execution-record.md) | You close a task of the backlog, or an attempt at a task ends. | Into `planning/records/`, named after the task. See [../planning/records/README.md](../planning/records/README.md). |
| [feature-spec.md](feature-spec.md) | A feature or change must be written down before work starts, with requirements that can be checked. | With the work it specifies. This repository has no fixed folder for it. |
| [review-report.md](review-report.md) | You report a review of one exact state of the source. | With the change it reviews; link it from the task's evidence record. |
| [poc-report.md](poc-report.md) | A small experiment answers one question before a design is committed to. | With the experiment's source; link it from the decision record it supports. |
| [benchmark-report.md](benchmark-report.md) | You claim something about speed, size or resource use, or judge a performance regression. | With the change it measures; link it from the task's evidence record. |
| [deployment-plan.md](deployment-plan.md) | A running environment is about to change. | With the release it deploys. Nothing in this repository deploys anything. |

What each template asks for:

| Template | Sections |
|---|---|
| architecture-decision.md | Header (status, date, requirements, source snapshot); Context; Options, as a comparison table; Decision and design; Verification and revisit triggers. |
| task-execution-record.md | Header (task, actions, requirements, dependency evidence, identities, times, outcome); Changes and rationale; Executed checks, as a table; Review; Limitations and follow-up dependencies; Completion decision. |
| feature-spec.md | Header (status, project, source snapshot, request); Problem and scope; Requirements and evidence, as a table; Design and risk; Execution scope; Completion. |
| review-report.md | Header (reviewer, candidate digest, what was reviewed); Findings, as a table; Coverage and limitations; Decision. |
| poc-report.md | Header (requirement, hypothesis, budget, snapshot and environment); Minimum experiment; Evidence and decision; Production gaps. |
| benchmark-report.md | Header (status, requirements, run); Question and criterion; Reproduction record; Results, as a table; Explanation and limits. |
| deployment-plan.md | Header (status); Identity and scope; Proposed changes; Authorization; Apply, health and recovery; Evidence. |

Three of the templates describe work that the engine does not do yet. They are for documents a
person writes by hand.

| Template | What is not built | Backlog tasks |
|---|---|---|
| benchmark-report.md | The engine has no benchmark or profiling commands. Planned, not built. | BRC-044 to BRC-049 |
| deployment-plan.md | The engine plans and applies no deployment. Planned, not built. | BRC-055, BRC-056 |
| poc-report.md | The engine has no proof-of-concept workflow. Planned, not built. | BRC-038 |

## How to fill a template

Every template starts with an HTML comment. It says when to use the template and how to fill it.
The comment is invisible when the file is rendered, so open the file as text.

1. Copy the template to its destination. Do not edit the file in this folder.

   ```bash
   cp templates/poc-report.md /tmp/demo/poc-storage.md
   ```

2. Delete the comment at the top of your copy.
3. Replace every placeholder, angle brackets included, with your content. Where a placeholder
   lists choices separated by `|`, keep exactly one of them.
4. Keep every heading, every field name and every column name. A reader, and a later tool, finds
   a fact by its name.
5. Write "none", "not applicable", "not measured" or "not run" where that is the truth. Do not
   delete the field. An empty answer and a missing question look the same to the reader.
6. Fill results in after the command has run, from what it printed. A field whose template text
   says "filled in after" stays empty until then.
7. Put a reference where a secret would go: the name of the vault entry, never the credential.
8. Check that no placeholder is left:

   ```console
   $ grep -n '<[^>]*>' /tmp/demo/poc-storage.md
   $ echo $?
   1
   ```

   `grep` prints nothing and exits 1 when no placeholder remains. On an untouched copy the same
   command lists every line that still needs an answer:

   ```console
   $ grep -c '<[^>]*>' templates/poc-report.md
   26
   ```

   The 26 lines are the title, the 24 fields, and one line of the top comment, which step 2
   removes.

## A filled-in example

This is `poc-report.md` filled in. The facts are those of the storage experiment of task BRC-005,
as its evidence record [../planning/records/BRC-005-073.md](../planning/records/BRC-005-073.md)
states them. The question was whether the engine's way of storing evidence survives a writer
process that is killed in the middle of a write. The output under "Observations" was produced by
running the experiment again for this page.

```markdown
# Proof of concept: Does the state database plus blob directory survive a killed writer?

- Requirement: BR-11 (Persistence and recovery)
- Hypothesis: If the intent is committed to the database before the blob is written, and the
  result is committed after the blob is published, then after a kill at any point a reader can
  tell three states apart: nothing recorded, outcome not known, and result recorded with intact
  evidence.
- Budget: One standalone example program, run locally. No change to product code.
- Snapshot and environment: Git base f2557d2529c581d0789cd1c6c0cd18021ccf3ee6, tested-input
  SHA-256 5490ad8e97a3eaac4be9ec7808db1e7239e736ce16541225d3d1985a1251b4ca. macOS 27.0.1 arm64,
  rustc and Cargo 1.96.0, SQLite 3.46.0 bundled through rusqlite 0.32.1.

## Minimum experiment

- Experiment: A single writer process records one check result: a row in an embedded SQLite
  database and one blob in a directory next to it. A parent process kills the writer at seven
  named points, then recovers with a fresh connection.
- Correctness oracle: The database passes its integrity check, and the row and the files are in
  the state expected for that kill point. A recorded result must reference a blob whose SHA-256
  matches.
- Inputs: One fixed payload of 29 bytes. Each trial starts in a fresh private directory.
- Tools: Rust 1.96.0; rusqlite 0.32.1 with bundled SQLite; sha2 0.10.9; tempfile 3.27.0.
- Decision criterion: All seven kill points recover to their expected state, and a blob that is
  changed or deleted after the result was committed is reported as unavailable.
- Assumptions: One writer at a time. WAL journaling with synchronous FULL and fullfsync on.

## Evidence and decision

- Commands: `cargo run --locked --offline --example storage_probe`
- Artifacts: `examples/storage_probe.rs`; the record `planning/records/BRC-005-073.md`.
- Observations:

      Embedded SQLite 3.46.0 | WAL | synchronous=FULL | fullfsync=ON
      before-intent-commit: Absent, temp=false, blob=false
      after-intent-commit: Prepared, temp=false, blob=false
      before-rename: Prepared, temp=true, blob=false
      after-rename: Prepared, temp=false, blob=true
      after-directory-sync: Prepared, temp=false, blob=true
      before-result-commit: Prepared, temp=false, blob=true
      after-result-commit: EvidenceIntact, temp=false, blob=true
      corrupt and missing committed evidence: unavailable

- Decision: supported
- Uncertainty: The result holds for this host and these SQLite settings. A recorded result with
  intact evidence shows that the record and the blob agree; it does not show that a feature is
  accepted.
- Next experiment: none needed for the storage decision; recovery on Linux needs its own run.

## Production gaps

- Error paths: Only a killed writer was exercised. Other failures were not examined.
- Scale: One row and one small blob per trial. No load and no concurrent writers.
- Portability: Run on macOS arm64 only. Linux was not tested.
- Security: Not examined by this experiment.
- Persistence: The storage choice, the single-writer assumption, and the upgrade and backup
  policy are recorded in ADR-005. At the time of the experiment no product code persisted runs.
- Observability: Not examined by this experiment.
- Documentation: The decision record ADR-005.
- Deployment: Not applicable; the experiment is a local example program.
```

Compare the example with the template. Every field is still there. "Security" and
"Observability" were not examined, and the report says so instead of dropping the lines. The
decision is one word from the three the template allows. The gaps are longer than the result,
which is normal for a proof of concept: it answers one question and leaves the rest open.

## What can go wrong

| What you see | Cause | What to do |
|---|---|---|
| A filled document still contains `<...>` | A placeholder was not replaced | Run the `grep` command from step 8 and answer each line it prints |
| A rendered template shows headings and field names and no instructions | Markdown renderers hide the top comment and treat some placeholders as HTML tags | Open the file as plain text |
| A table in the filled document renders as broken rows | A cell contains a vertical bar, which Markdown reads as a column separator | Write the choices with "or" instead of a vertical bar |
| The generator prints `warning: planning/tasks.json names evidence file planning/records/BRC-075.md, which does not exist` | The backlog names a task record that has not been written | Copy `task-execution-record.md` to that path and fill it in |
| A record was filled in before the checks ran | The template was treated as a form to complete, not as a report of what happened | Discard the results, run the checks, and fill the fields from the output |
| A field does not apply and was deleted | The author thought an empty field looks wrong | Put the field back with "not applicable"; the reader needs to see that the question was asked |

**Read next:** [../planning/records/README.md](../planning/records/README.md) for how task
records are read and written, [../planning/README.md](../planning/README.md) for the backlog
they belong to, and [../docs/decisions.md](../docs/decisions.md) for the decision records.
