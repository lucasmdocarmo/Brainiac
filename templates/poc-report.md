<!--
Use this template for a proof of concept: a small, bounded experiment that answers one question
before a design is committed to, such as "does this storage layout survive a killed writer?".
Write the header and "Minimum experiment" before you run anything, and the rest afterwards. How to
fill it: copy the text below this comment, replace every <...>, keep the headings, and delete this
comment. A proof of concept ends in one of three words: supported, rejected or inconclusive. It
never ends in production code, so list what is missing under "Production gaps".
-->

# Proof of concept: <the question, as a question>

- Requirement: <identifier of the requirement the question comes from>
- Hypothesis: <a statement that the experiment can show to be false>
- Budget: <the time and resources the experiment may use before it stops>
- Snapshot and environment: <the source revision, and the machine, OS, toolchain and library versions>

## Minimum experiment

- Experiment: <the simplest experiment that separates the workable option from the unworkable one>
- Correctness oracle: <how the experiment knows a result is right or wrong>
- Inputs: <the data and the cases it runs>
- Tools: <the programs and libraries it uses>
- Decision criterion: <the measurable result that decides the outcome, fixed before the run>
- Assumptions: <what the experiment takes for granted>

## Evidence and decision

- Commands: <the exact commands that were run>
- Artifacts: <where the source of the experiment and its output are kept>
- Observations: <what was observed, as printed>
- Decision: <supported | rejected | inconclusive>
- Uncertainty: <what the result does not settle>
- Next experiment: <the experiment that would settle it; "none needed" if the decision is firm>

## Production gaps

Passing this experiment does not pass any production gate. List what a real implementation still
needs.

- Error paths: <failures the experiment did not handle>
- Scale: <sizes and loads it did not reach>
- Portability: <platforms it did not run on>
- Security: <threats it did not consider>
- Persistence: <durability, upgrade and backup questions left open>
- Observability: <logging, metrics and diagnostics that are missing>
- Documentation: <what would have to be written>
- Deployment: <what would be needed to ship and run it>
