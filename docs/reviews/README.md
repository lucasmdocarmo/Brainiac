# Review records

**Who this is for:** anyone who wants to know how a statement in the kit or a decision in the
engine was checked, and anyone about to add a record.

The files in the three folders below are **records**: each says what was checked, how, and what
was found, on the day it was written. A record is never rewritten. It may name a file, a command
or a product spelling that has since changed (the kit's two halves were separate projects when
most of these were written, and their names appear here as they were). When a later check finds
something new, a dated line is added at the end of the record.

| Folder | What it holds |
|---|---|
| [`cpp/`](cpp/) | One log per C++ skill: every fact checked against a primary source, every example compiled (GCC and Clang through Compiler Explorer, MSVC where the code is portable), and the examples that could not be compiled, with the reason. Also `kit-infrastructure.md` (the hooks, rules, commands and agents), `shared-cpp-references.md` (the nine reference files three skills share), `source-review.md` (the review of the material the kit started from), and the changelog and roadmap of the C++ kit as they stood at version 0.4.1. |
| [`rust/`](rust/) | The same for the Rust skills: examples compiled and run on the Rust Playground (stable Rust 1.100, edition 2024) with rustfmt and Clippy, `unsafe` code run under Miri, assembly taken from Compiler Explorer. Also `kit-infrastructure.md` and the changelog and roadmap of the Rust kit at version 0.3.0. |
| [`engine/`](engine/) | `source-analysis.md`: the analysis of the projects that were studied before the engine was designed. `blueprint-integration.md`: how the engine relates to the Blueprint workflow format it validates. `validation-at-revision-2.md`: the hand-written validation summary of the backlog as it stood at revision 2, with the corrections made in two planning reviews. `handover-2026-11.md`: the hand-over note the engine carried before this documentation existed. |

## How to read a skill's log

Open the log with the skill's name, for example [`cpp/cpp-stl.md`](cpp/cpp-stl.md). A log lists,
per reference file of the skill: the sources each statement was checked against, the compiler and
flags each example was built with, corrections made to the skill as a result, and what could not
be verified. If you doubt a statement in a skill, its log tells you whether and how it was checked.

## How to add to a log

After you change a skill (see [authoring](../kit/authoring.md)), append to its log:

```text
## YYYY-MM-DD: <what changed>
- Checked <statement> against <primary source, with section or URL>.
- Compiled <example> with <compiler and version, flags>: <result>.
- Not verified: <what, and why>.
```

Append; do not edit earlier entries. These folders are not checked by `eng/check-docs.sh`, because
a record must be free to name things as they were.

**Read next:** [how skills are written and verified](../kit/authoring.md), and the engine's task
records in [`planning/records/`](../../planning/records/README.md).
