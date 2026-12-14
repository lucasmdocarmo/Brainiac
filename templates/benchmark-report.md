<!--
Use this template when you claim that something is faster, slower, smaller or within a limit, or
when you need to decide whether a change is a performance regression. Write the first two sections
before you measure: a criterion chosen after seeing the numbers proves nothing. How to fill it:
copy the text below this comment, replace every <...>, keep the headings and the column names, and
delete this comment. Write "not measured" or "not controlled" where that is the truth; do not
leave a field out. Keep timing runs apart from sanitizer and debug runs. The engine has no
benchmark commands yet (planned, not built: BRC-044 to BRC-049); this report is written by hand.
-->

# Benchmark report: <the experiment in a few words>

- Status: <planned | measured | inconclusive>
- Requirements: <identifiers of the requirements the measurement serves>
- Run: <identifier of the run or session the measurements belong to>

## Question and criterion

- Hypothesis: <the performance statement being tested, written so that it can turn out false>
- Metric and unit: <what is measured, for example p99 latency in microseconds>
- Workload: <the operation mix and input the system is driven with>
- Supported operating region: <the range of sizes and loads for which the result is meant to hold>
- Acceptance or regression criterion: <the threshold decided before measuring, with its unit>
- Timed region: <where the clock starts and stops>
- Included in the timed region: <queueing, I/O, setup, allocation, data transfers: say yes or no for each>

## Reproduction record

- Baseline and candidate source, build and artifact digests: <commit and digest for each side>
- Hardware, OS, architecture, CPU topology and available controls: <machine, kernel, cores and sockets, and what you could pin or disable>
- Compiler, library and linker versions and complete relevant flags: <versions and the full flag list>
- Dataset size, distribution, seed and correctness oracle: <the input, and how a wrong answer would be detected>
- Concurrency, intended and achieved load, cache and allocator state: <threads, target rate, measured rate, warm or cold caches, allocator>
- Clock, warmup, trials, ordering, samples and variability method: <which clock, warmup length, number of trials, run order, samples per trial, how spread is computed>
- Command argv, cwd and env references, raw samples and profiler artifacts: <where the exact commands and the raw data are stored>
- Uncontrolled conditions and unsupported measurements: <what you could not hold constant, and what you could not measure>

## Results

One row per metric. The verdict follows from the criterion written above, not from the impression
the numbers give.

| Metric | Baseline | Candidate | Variability | Criterion | Verdict |
|---|---|---|---|---|---|
| <metric and unit> | <measured value> | <measured value> | <spread, and the method that produced it> | <the criterion decided before measuring> | <pass, fail or inconclusive> |

## Explanation and limits

- Mechanism: <algorithm -> memory layout and accesses -> hardware or OS mechanism -> the observed result>
- Correctness checks: <how you know both sides still compute the right answer>
- Competing explanations: <other causes that would produce the same numbers, and how each was ruled out or not>
- Sanitizer and debug runs: <"kept separate from timing", with where their results are>
- Limits of the samples: <too few samples for a tail percentile, load-generator bias, noise>
- Scope of the claim: <what the result does not show; a microbenchmark is not an end-to-end result without its own evidence>
