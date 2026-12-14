---
description: "Investigates a C++ crash, hang, memory corruption, undefined behaviour, data race or wrong result to a proven cause: keeps the evidence, reproduces the failure or measures its rate, minimises, lets a tool find it first (sanitizers, the debugger, a core dump, rr record and replay, a fuzzer) in the order the cpp-debugging skill gives, states the mechanism with values from the evidence, adds the failing test, fixes the cause, and proves the fix with counts. Use when a program crashes, hangs, corrupts memory, gives a wrong result, fails only optimised or only in production, or a sanitizer reports."
argument-hint: "<symptom, failing test, core file or sanitizer report>"
---

Arguments: $ARGUMENTS

Find the cause, prove it, fix it, and keep a test that would catch it again. Load
`.claude/skills/cpp-debugging/SKILL.md` first; its section 1 is the order of work and its
`references/method-and-triage.md` the method. Performance problems (where the time goes) are
`/cpp-optimize`, not this command.

Rules for this run:

- **Git:** none. Bisecting through history needs git: write the test script `git bisect run` would
  use (exit 0 good, 1 bad, 125 cannot test) and let the user run git.
- **Evidence is sensitive.** Cores, minidumps, recordings and logs contain memory: keys, credentials,
  personal data. Quote only what the explanation needs; never paste memory contents wholesale.
- **Machine settings are the administrator's:** `core_pattern`, `ptrace_scope`, `perf_event_paranoid`,
  system-wide core limits. Describe the change; do not make it.
- **A running service:** never attach a debugger to a production process. On a process the user
  owns, a stack snapshot stops it for a moment: ask before taking one.

## 1. Keep the evidence and frame the problem

Do not restart, rebuild or experiment on the only copy of the evidence. Write down: the symptom;
where it happened (test, CI, production); the build (compiler, flags, build type, build ID); since
when; how often; the inputs and the load. Find the standard the code builds with.

## 2. Classify

Pick the first tool from the "First tool by symptom" table of the skill (section 2): a crash with or
without a core, heap corruption, a wrong value, different behaviour at `-O0` and `-O2`, a hang with
or without CPU, an intermittent failure with threads, a crash before `main`, garbage at a library
boundary, malformed input.

## 3. Reproduce

- A failing test: `ctest --test-dir <dir> -R '<name>' --output-on-failure --no-tests=error` (a
  pattern that matches nothing otherwise "passes").
- Intermittent: measure the rate first, `ctest --test-dir <dir> -R '<name>' --repeat until-fail:<n>
  --output-on-failure --no-tests=error` (`--repeat` needs CMake 3.17, `--test-dir` 3.20), or the
  framework's own repeat option (`--gtest_repeat=<n>`). A rate is a reproduction: it is what proves a
  fix later.
- Not reproducible: do not guess a fix. Add what will explain the next occurrence (an assertion on
  the suspected invariant, a core with build IDs, a flight recorder) and say so.

## 4. Let a tool find it

| Suspicion | Tool | Where in the skill |
|---|---|---|
| Memory corruption, crash, undefined behaviour | the AddressSanitizer + UndefinedBehaviorSanitizer build of `.claude/commands/cpp-validate.md` step 5, then the reproduction; `ASAN_OPTIONS=abort_on_error=1:disable_coredump=0` when a core is wanted | `references/sanitizers-memory.md`, `references/sanitizers-ub-threads-realtime.md` |
| Data race, intermittent failure with threads | the ThreadSanitizer build, then the reproduction | `references/concurrency-debugging.md` |
| Uninitialised read | MemorySanitizer (every library instrumented) or Valgrind Memcheck | `references/sanitizers-memory.md` |
| Hang | two stack snapshots a few seconds apart: `gstack <pid>` or `eu-stack -p <pid>`, or `gdb -batch -ex 'thread apply all bt' -p <pid>`; then the owner of each mutex a thread waits on | `references/concurrency-debugging.md` section 2 |
| A core file | `gdb <binary> <core>`, then `thread apply all bt` and `p $_siginfo`, with the binary whose build ID matches the core | `references/core-dumps-and-debug-info.md` section 3 |
| Wrong value, deterministic | rr: record, replay, a watchpoint on the value (`watch -l`), `reverse-continue`; check rr's hardware requirements first | `references/gdb-and-rr.md` |
| Only fails optimised | sanitizers on the optimised build, then flags as diagnostics | `references/method-and-triage.md` section 4 |
| Malformed input crashes a decoder | a fuzz target under ASan and UBSan | `references/fuzzing.md` |

GDB and rr sessions are interactive. Inside a tool call, use GDB's batch mode (`-batch -ex '<cmd>'`);
for anything longer, give the user the session to run and ask for its output. A clean sanitizer run
is evidence, not proof: the optimiser can remove a defect before the instrumentation sees it.

For a long investigation (a core to walk, several sanitizer configurations, many logs), hand steps 3
to 5 to the `cpp-debugger` agent with the evidence, the reproduction command and the build
directories; for a race or a memory-ordering question, to the `cpp-concurrency-specialist` agent.
Neither can ask the user anything, so give them what they need. Re-check the decisive evidence
yourself before fixing.

## 5. Minimise and state the mechanism

- Shrink the input, then the configuration, then the code path, until the failure is fast and
  reliable. The reduced case becomes the regression test.
- State one cause that explains every observation, with addresses or values from the evidence, and
  a prediction it makes that has not been checked yet. Check it. A step that says "somehow" means the
  investigation is not finished.

## 6. Test first, then fix

1. Add a regression test in the repo's framework that fails now, for the reason found
   (`.claude/skills/cpp-testing/SKILL.md`; the `cpp-test-engineer` agent for a harder harness). Run
   it under the sanitizer that detects this class.
2. Fix the cause, not the symptom: no sleep for a race, no `-fno-strict-aliasing` or `-fwrapv` kept
   because "it fixed it", no catch-all that hides a crash. A fix that changes a public API or ABI,
   touches a declared hot path, or is large: show the plan first and ask.

## 7. Prove it

- The reproduction fails before the fix and passes after it; with the fix edited back temporarily,
  it fails again.
- Intermittent: the same number of runs before and after, with the counts in the report (for
  example 7 failures in 2,000 runs before, none in 2,000 after).
- The full test suite, and the sanitizer configuration for this class
  (`.claude/commands/cpp-validate.md` step 5).
- A fix on a declared hot path: the latency percentiles before and after, from the release build
  (`/cpp-benchmark`), or "not measured".
- Search for the same pattern elsewhere (Grep, a clang-tidy check, a warning) and report each place.

## 8. Report

```markdown
## Debug: <symptom>
**Cause:** <the mechanism, step by step, with values from the evidence>
**Fix:** <what changed, file:line>
**Test:** <name; fails before, passes after; runs under <sanitizer>>
**Proof:** <runs and counts, sanitizer results, revert check>
**Same pattern elsewhere:** <places, or "searched with <how>: none">
**Not proven:** <what remains uncertain, and what would settle it>
```

List the files changed and what to commit (run no git command), and append one line to
`.claude/progress.log`.
