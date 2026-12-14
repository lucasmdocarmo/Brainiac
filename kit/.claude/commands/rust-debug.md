---
description: "Investigates a Rust panic, crash, hang, deadlock, memory corruption, undefined behaviour, data race or wrong result to a proven cause: keeps the evidence, reproduces the failure or measures its rate, minimises, lets a tool find it first (backtraces, Miri under Stacked and Tree Borrows, the sanitizers, rust-gdb on a core or a live process, rr record and replay, loom, tokio-console, a fuzzer) in the order the rust-debugging-profiling-observability skill gives, states the mechanism with values from the evidence, adds the failing test, fixes the cause, and proves the fix with counts. Use when a program panics, crashes, hangs, corrupts memory, gives a wrong result, fails only in release or only in production, or Miri or a sanitizer reports."
argument-hint: "<symptom, failing test, panic message, core file or report>"
---

Arguments: $ARGUMENTS

Find the cause, prove it, fix it, and keep a test that would catch it again. Load
`.claude/skills/rust-debugging-profiling-observability/SKILL.md` first; sections 1 to 3 of its
`references/playbook-and-review.md` are the method. Performance problems (where the time goes)
are `/rust-optimize`, not this command.

Rules for this run:

- **Git:** none. Bisecting through history needs git: write the test script `git bisect run`
  would use (exit 0 good, 1 bad, 125 cannot test) and let the user run git. A regression across
  compiler versions is found with `cargo-bisect-rustc` and a script
  (`references/debuggers-and-crashes.md`, section 10); it downloads toolchains, so the user runs
  it.
- **Evidence is sensitive.** Cores, recordings and logs contain memory: keys, credentials,
  personal data. Quote only what the explanation needs; never paste memory contents wholesale.
- **Machine settings are the administrator's:** `core_pattern`, `ptrace_scope`,
  `perf_event_paranoid`, system-wide core limits. Describe the change; do not make it. Installing
  nightly, Miri, `rust-src`, rr or cargo-careful is the user's decision: check
  `rustup toolchain list` before a `cargo +nightly` command, and run it with
  `RUSTUP_AUTO_INSTALL=0`, because rustup otherwise installs a missing toolchain by itself
  (`.claude/commands/rust-validate.md`, step 0).
- **A running service:** never attach a debugger to a production process. On a process the user
  owns, a stack snapshot stops it for a moment: ask before taking one.

## 1. Keep the evidence and frame the problem

Do not restart, rebuild over or experiment on the only copy of the evidence. Write down: the
symptom (the panic message and location, the signal, the wrong value); where it happened (test,
CI, production); the build (Rust version, profile, `panic` strategy, `overflow-checks`, target,
`rustflags`); since when; how often; the inputs and the load. Find the edition and whether the
code path includes `unsafe`, FFI, atomics or async tasks.

## 2. Classify

Pick the first tool from "Symptom to first tool" in section 2 of `references/playbook-and-review.md`.
What is specific to Rust:

- **A panic** names a broken assumption: read it with the backtrace (`RUST_BACKTRACE=1`, or
  `full` for every frame; `references/debuggers-and-crashes.md`, section 4).
- **A crash in safe Rust** (`SIGSEGV`, `SIGBUS`, heap corruption) comes from `unsafe` code, FFI,
  a dependency's `unsafe`, or a stack overflow, which aborts the process and cannot be caught.
- **Only in release:** overflow checks are off in release by default, so arithmetic that panics
  in tests wraps there; `debug_assert!` is compiled out; and undefined behaviour in `unsafe` code
  may only show when optimised. Presume undefined behaviour until Miri and the sanitizers say
  otherwise.
- **A hang:** a deadlock, a livelock, an executor thread blocked by a synchronous call, or a
  task that waits for a wake-up that never comes.
- **Intermittent with threads:** a data race in `unsafe` code, a wrong `Ordering`, or a logic
  race in safe code (a lost update between two locks).

## 3. Reproduce

- **A failing test:** `cargo test -p <crate> <test path> -- --exact`, and check that the summary
  says one test ran: a filter that matches nothing exits 0 with `running 0 tests`.
- **Intermittent:** measure the rate first. With cargo-nextest 0.9.103 or later,
  `cargo nextest run -p <crate> --stress-count=<n> <filter>`; otherwise build once with
  `cargo test --no-run -p <crate> --message-format=json`, take the test executable from the
  `executable` field, and run `<executable> <test path> --exact` in a loop, counting failures. A
  rate is a reproduction: it is what proves a fix later. `rr record --chaos` in a loop catches a
  failing run to replay (`references/debuggers-and-crashes.md`, section 7).
- **Not reproducible:** do not guess a fix. Add what will explain the next occurrence (an
  assertion on the suspected invariant, a panic hook that records the context, line tables and a
  kept debug file for the core) and say so.

## 4. Let a tool find it

| Suspicion | Tool | Where in the skill |
|---|---|---|
| Undefined behaviour in `unsafe` code, a crash, corruption | Miri on the tests that reach the code, under both models: `cargo +nightly miri test -p <crate> <filter>`, then with `MIRIFLAGS="-Zmiri-tree-borrows"`; for FFI and system calls Miri cannot run, the AddressSanitizer build of `.claude/commands/rust-validate.md` step 7 | `references/ub-detection.md`, sections 2 and 3 |
| A data race or intermittent failure with threads | ThreadSanitizer (step 7 of `rust-validate.md`; it does not understand `fence`), Miri with `-Zmiri-many-seeds=0..64`, loom for a lock-free protocol | `references/ub-detection.md`; `.claude/skills/rust-lock-free-concurrency/references/verification.md` |
| Only in release | The same test in release with overflow checks on (`CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=true cargo test --release ...`), Miri, the sanitizers; `cargo +nightly careful test` runs the tests with a standard library built with debug assertions, plus extra checks | `references/ub-detection.md`, section 4 |
| A core file | `rust-gdb <binary> <core>`, or `coredumpctl debug --debugger=rust-gdb <pid>`; then `thread apply all bt`, with the binary whose build ID matches the core. An ordinary panic leaves a core only with `panic = "abort"` (with `unwind`, a panic in the main thread exits with status 101); a panic that cannot unwind (out of an `extern "C"` function since Rust 1.81, or inside the panic hook) aborts under either strategy | `references/debuggers-and-crashes.md`, section 5 |
| A hang | Two stack snapshots a few seconds apart: `rust-gdb -q -batch -ex 'thread apply all bt' -p <pid>` or `eu-stack -p <pid>`; read them with the table of section 6 | `references/debuggers-and-crashes.md`, section 6 |
| An async service stalls | Tokio's runtime metrics; tokio-console or a task dump in a diagnostic build (`tokio_unstable`) | `references/debuggers-and-crashes.md`, section 8 |
| A wrong value, deterministic | rr: `rr record <binary>`, `rr replay -d rust-gdb`, a watchpoint on the value (`watch -l`), `reverse-continue`; check rr's hardware requirements first | `references/debuggers-and-crashes.md`, section 7 |
| Malformed input crashes a decoder | A fuzz target (`cargo fuzz`, nightly) and a property test | `.claude/skills/rust-unsafe-ffi-security/references/supply-chain-and-verification.md`, section 5 |
| Memory grows | Leak, unbounded growth, fragmentation or retention: live heap bytes against RSS | `.claude/skills/rust-memory-allocators/references/review-checklist.md` |

GDB and rr sessions are interactive. Inside a tool call, use batch mode (`-batch -ex '<cmd>'`);
for anything longer, give the user the session to run and ask for its output. A clean Miri or
sanitizer run is evidence about the paths that ran, not proof.

For a long investigation (a core to walk, several Miri or sanitizer configurations, many logs),
hand steps 3 to 5 to the `rust-debugger` agent with the evidence, the reproduction command and
the build options; for a race or a memory-ordering question, to the `rust-concurrency-specialist`
agent. Neither can ask the user anything, so give them what they need. Re-check the decisive
evidence yourself before fixing.

## 5. Minimise and state the mechanism

- Shrink the input, then the configuration, then the code path, until the failure is fast and
  reliable. The reduced case becomes the regression test.
- State one cause that explains every observation, with values from the evidence, and a
  prediction it makes that has not been checked yet. Check it. A step that says "somehow" means
  the investigation is not finished.

## 6. Test first, then fix

1. Add a regression test in the repo's style that fails now, for the reason found
   (`.claude/skills/rust-idioms/references/testing.md`; the `rust-test-engineer` agent for a
   harder harness). Run it under the tool that detects this class: Miri for `unsafe`, loom for a
   protocol, ThreadSanitizer for a race.
2. Fix the cause, not the symptom: no sleep for a race, no `catch_unwind` that hides a panic, no
   `wrapping_*` that hides an overflow without deciding what the value should be, no `unsafe` to
   get past a check, no `#[ignore]` or `#[cfg_attr(miri, ignore)]`. A fix that changes the public
   API, touches a declared hot path, or is large: show the plan first and ask.

## 7. Prove it

- The reproduction fails before the fix and passes after it; with the fix edited back
  temporarily, it fails again.
- Intermittent: the same number of runs before and after, with the counts in the report (for
  example 7 failures in 2,000 runs before, none in 2,000 after).
- The full test suite (an empty run is a failure), and Miri, loom or the sanitizer that covers
  this class (`.claude/commands/rust-validate.md` steps 6 and 7).
- A fix on a declared hot path: the latency percentiles before and after, from the release build
  (`/rust-benchmark`), or "not measured".
- Search for the same pattern elsewhere (Grep, a Clippy lint for this run from
  `.claude/skills/rust-code-review/references/lints-and-tools.md`) and report each place.

## 8. Report

```markdown
## Debug: <symptom>
**Cause:** <the mechanism, step by step, with values from the evidence>
**Fix:** <what changed, file:line>
**Test:** <name; fails before, passes after; runs under <Miri, loom, TSan or plain>>
**Proof:** <runs and counts, Miri and sanitizer results, revert check>
**Same pattern elsewhere:** <places, or "searched with <how>: none">
**Not proven:** <what remains uncertain, and what would settle it>
```

List the files changed and what to commit (run no git command), and append one line to
`.claude/progress.log`.
