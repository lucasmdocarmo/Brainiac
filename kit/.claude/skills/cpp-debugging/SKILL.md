---
name: cpp-debugging
description: Debugging C++ on Linux first, with Windows in outline - a method from reproduction to a proven cause and a checklist per symptom; GDB in depth (breakpoints, watchpoints, catchpoints, threads, scheduler locking, non-stop mode, optimised code, pretty-printers, reverse execution, gdbserver, init-file safety) with a verified GDB to LLDB command map, WinDbg and Visual Studio; rr record and replay with its hardware requirements and chaos mode; core dumps (core_pattern, coredump_filter, systemd-coredump, matching binaries by build ID), DWARF, split and compressed debug information, debuginfod, symbolisation, std::stacktrace (C++23) and an async-signal-safe crash handler; the sanitizers with their mechanisms, blind spots and options (ASan, LSan, MSan, HWASan and MTE, GWP-ASan, UBSan, TSan, RealtimeSanitizer, TypeSanitizer, MSVC), library assertion modes, Valgrind; hangs, deadlocks, data races and failures that will not repeat; memory corruption, lifetime bugs, one-definition-rule violations, initialisation order, ABI mismatches and suspected miscompilations; and fuzzing with libFuzzer, AFL++, honggfuzz and FuzzTest including complete targets. Use when a program crashes, hangs, corrupts memory, gives wrong results, fails only when optimised or only in production, when choosing or reading a sanitizer, setting up core dumps or debug information for a release, writing a fuzz target, or reviewing whether a fix is proven.
---

# Debugging C++: crashes, corruption, races, hangs and proof

This skill is for finding the cause of a defect in a C++ program and proving it, on systems where
stopping the process is expensive and the failure may not come back. Performance investigations
(where the time goes) are a different subject: `.claude/skills/cpp-profiling-observability/SKILL.md`
and `.claude/skills/low-latency-hpc-engineering/SKILL.md`.

Every statement was checked on 2026-11-27 against primary sources: the manuals of GDB 18.1, GCC
16.2, Clang and LLVM 23.1, LLDB 23, Valgrind 3.28, rr 5.10.0, elfutils 0.198, the Linux man-pages and
kernel documentation, Microsoft Learn, and the tools' own sources where the manual is silent. Each
reference file lists its sources. Nineteen example programs are complete; they compile without
warnings on GCC 16.2, Clang 23.1 (libstdc++ 15 and libc++ 23) and MSVC 19.51 and run clean, and
every sanitizer or fuzzer report quoted was reproduced on Compiler Explorer with the flags shown.
Debugger sessions and shell commands could not be executed where this was written; they are marked
"not executed here" and were checked option by option against the manuals.

Find the standard the target builds with first (`.claude/skills/cpp-standards/SKILL.md`). A tag
such as (C++23) means the feature does not exist below that standard.

## Reference files

| File | Read it for |
|---|---|
| `references/method-and-triage.md` | reproduce, minimise, bisect, hypothesise, verify; a checklist per symptom; memory corruption and lifetime bugs; "only fails optimised" with flags as diagnostics, pass bisection and `cvise`; ODR violations; initialisation and destruction order; ABI mismatches; what counts as proof |
| `references/gdb-and-rr.md` | building for the debugger; breakpoints, watchpoints, catchpoints; inspecting; pretty-printers; threads, scheduler locking, non-stop mode; optimised code; GDB's own recording; `rr` requirements, costs, workflow and chaos mode; `gdbserver`; init-file safety |
| `references/lldb-windbg-visual-studio.md` | the GDB to LLDB command map; PDBs, symbol servers, minidumps, WinDbg commands, Time Travel Debugging, Visual Studio features; RenderDoc |
| `references/core-dumps-and-debug-info.md` | what to archive per release; getting a core (`core_pattern`, `coredump_filter`, `systemd-coredump`, `gcore`); reading one; DWARF 4 and 5, CFI and frame pointers; separate, split and compressed debug information, `dwz`, debuginfod; symbolisation; `std::stacktrace`; a crash handler; `strace` and `ltrace` |
| `references/sanitizers-memory.md` | ASan's shadow memory, redzones, quarantine and fake stack; every report type with a program; options; container annotations; initialisation order; LSan; MSan; HWASan and Arm MTE; GWP-ASan; MSVC `/fsanitize=address` and `/RTC`; Valgrind Memcheck; glibc checks |
| `references/sanitizers-ub-threads-realtime.md` | UBSan check groups per compiler, recover, trap and minimal modes; TSan's model, reports, limits and suppressions; Helgrind and DRD; RealtimeSanitizer and `[[clang::nonblocking]]`; TypeSanitizer; libstdc++ and libc++ assertion modes; which configurations to run |
| `references/concurrency-debugging.md` | classifying a concurrency failure; snapshots of a hung process; finding a mutex owner in a live process or a core; lock-order tools and a run-time lock hierarchy; triage of a race report; making intermittent failures frequent or replayable; a stress harness |
| `references/fuzzing.md` | what a fuzzer can find; engines and their state; a complete parser target with properties; a stateful target against a model; libFuzzer options; seeds, dictionaries, structure; AFL++, honggfuzz, FuzzTest, OSS-Fuzz; handling a finding; CI |

Related kit content: sanitizer and fuzzer wiring in CMake in
`.claude/skills/cpp-testing/references/coverage-sanitizers-fuzzing.md`; flags per compiler in
`.claude/skills/cpp-build-tooling/references/warnings-hardening-sanitizers.md`; undefined behaviour
as an optimisation input and reading assembly in `.claude/skills/cpp-compilers-codegen/SKILL.md`;
memory orderings and lock-free verification in `.claude/skills/cpp-lock-free-concurrency/SKILL.md`;
allocators that cooperate with sanitizers in `.claude/skills/cpp-memory-allocators/SKILL.md`.

## 1. Decide in this order

1. **Keep the evidence.** The core, the log, the sanitizer report, the failing input, the build ID.
   Do not restart, rebuild or "try something" on the only copy.
2. **Classify the symptom** (table in section 2) and pick the first tool from it.
3. **Reproduce**, or measure the failure rate. No reproduction: add what will explain the next
   occurrence and stop guessing.
4. **Let a tool find it before a person reads code**: a sanitizer on the reproduction, a
   watchpoint under `rr`, a fuzzer on the decoder. Reading comes after the tool has named a place.
5. **Minimise and bisect** when the tools are silent.
6. **State the mechanism**, predict something from it, test the prediction.
7. **Fix, prove, keep the test** (`references/method-and-triage.md` section 8).

## 2. First tool by symptom

| Symptom | First | Then |
|---|---|---|
| crash with a core | all threads' stacks, `$_siginfo`, build IDs match | ASan and UBSan on a reproduction |
| crash, no core | make cores work (`references/core-dumps-and-debug-info.md` section 2), kernel log line, symbolise the address | |
| heap corruption message from glibc, or a crash far from any plausible cause | ASan | `rr`: watchpoint on the damaged bytes, `reverse-continue` |
| wrong value, deterministic | `rr` or a debugger: watch the value backwards to its origin | UBSan, MSan or Memcheck |
| different behaviour at `-O0` and `-O2` | ASan, UBSan, TSan on the optimised build | flags as diagnostics, then TypeSanitizer (`references/method-and-triage.md` section 4) |
| hang, no CPU | `gstack` or `eu-stack` twice; mutex owners | a core for offline analysis |
| hang, full CPU | several stack snapshots of the busy thread | |
| intermittent wrong result or crash with threads | TSan on the failing test | `rr record --chaos` in a loop; the stress harness |
| crash before `main` | `starti`; ASan `check_initialization_order=1:strict_init_order=1` | |
| garbage at a library boundary | `sizeof` and offsets from both sides; build flags of both | GCC `-flto` for `-Wodr` |
| allocation or blocking call on a real-time path | RealtimeSanitizer; a counting `operator new` | Function Effect Analysis |
| malformed input crashes the decoder | a fuzz target with ASan and UBSan | keep the corpus in CI |
| only in production | hardened library checks, GWP-ASan, a flight recorder, cores with build IDs | capture and replay the input |

## 3. Rules

### Evidence and builds

- **Every binary that can reach production has archived debug information keyed by build ID**, and
  logs its build ID at start-up. A core without the exact binary is close to useless.
- **Build releases with `-g` and split the debug information off.** It does not change the
  generated code. Pass `-Wl,--build-id` explicitly: not every toolchain adds it (measured).
- **Test that a core is actually produced** for a process of production size: limits,
  `core_pattern`, the size caps of `systemd-coredump`, and `coredump_filter` for shared and
  huge-page mappings, which are left out by default.
- **Never compare a `-O0` build with the release build to find a release-only bug.**

### Debugger

- **A debugger stops the process.** On a live service take one snapshot
  (`gdb -batch -ex 'thread apply all bt' -p PID`) or a core and leave; use non-stop mode when one
  thread must be examined while the rest keep running.
- **Watch memory, not names**: `watch -l expr`. Check that GDB answered "Hardware watchpoint".
- **Conditional breakpoints and `dprintf` on a hot line change timing by orders of magnitude.**
- **`scheduler-locking` defaults to `replay`**, not `off`; `step` or `on` holds other threads and
  can stall the session on a lock they own.
- **Init files and auto-loaded scripts are code.** Do not widen `auto-load safe-path` for a
  directory you did not write; open unknown binaries and cores with `-nx`.
- **In a core nothing can be called**: read members, do not call accessors, and write
  pretty-printers that way.

### rr

- **Check the requirements before planning on it**: a supported CPU, hardware performance counters
  visible (not in most cloud virtual machines), `perf_event_paranoid` low enough.
- **rr runs every thread on one core.** It is for debugging a recorded failure, never for timing.
- **For an intermittent failure: `rr record --chaos` in a loop**, then replay the failing trace as
  often as needed, backwards.

### Sanitizers

- **ASan and TSan cannot be combined; UBSan combines with either.** Two configurations at least.
- **`-fno-sanitize-recover=all`**, or UBSan prints and the run still exits with 0 (measured).
- **The check groups differ**: Clang 23.1's `undefined` does not include `vptr`; GCC's does not
  include `float-cast-overflow` (both measured). Add them explicitly.
- **The optimiser runs before the instrumentation.** A defect it folds away is not reported:
  GCC removes `x + 1 > x` even at `-O0`; a buffer that is written and never read can disappear
  with its overflow. A clean sanitizer run is evidence, not proof.
- **ASan checks addressability, not provenance.** An overflow that lands in another live object,
  an access inside a custom allocator's block, and code that was not instrumented are invisible.
- **Container overflow needs annotated containers**: automatic in libc++, `_GLIBCXX_SANITIZE_VECTOR`
  in libstdc++, and the whole program built the same way.
- **To get a core from an ASan report**: `ASAN_OPTIONS=abort_on_error=1:disable_coredump=0`.
- **MSan needs every library instrumented**, including the C++ standard library; otherwise use
  Memcheck for uninitialised reads.
- **TSan reports races that were executed, on synchronisation it can see.** It does not judge
  memory orderings and does not model `atomic_thread_fence` (GCC warns with `-Wtsan`).
- **TypeSanitizer is experimental** by its own documentation: a report is a strong lead, silence
  is nothing.
- **Sanitizer builds are not for latency numbers and not for production.** What can stay on in
  production: library hardening, trap-mode checks whose cost was measured, GWP-ASan, MTE.

### Concurrency

- **Name threads.** Classify each blocked thread; for a mutex waiter find the owner
  (`__data.__owner` is the owner's LWP in glibc) and follow the chain.
- **A race report is a fact about ownership**: fix who owns the object and how the other thread
  reaches it, not the two lines. No suppressions for code you can change.
- **Do not debug a race with `printf`**: it synchronises. Record into a per-thread ring instead.
- **A fix for an intermittent failure is proven by counts**: enough runs to have seen several
  failures before, none after, and failure again when the fix is reverted.

### Undefined behaviour and "compiler bugs"

- **A failure that changes with the optimisation level is undefined behaviour or a race until
  proven otherwise.** `-fno-strict-aliasing`, `-fwrapv`, `-fno-delete-null-pointer-checks` and
  `-ftrivial-auto-var-init` are instruments that name the broken rule; the fix is in the code.
- **Suspect the compiler last, and then prove it** with a reduced, sanitizer-clean file, a pass
  bisection, and a report in the form the project asks for.
- **ODR violations are silent without LTO.** GCC `-flto` reports them (`-Wodr`); a periodic LTO
  build is worth having for that alone.

### Fuzzing

- **A fuzzer finds what the process detects**: build with ASan and UBSan and assert properties
  (round trip, agreement with a model, invariants), not only "does not crash".
- **Targets are deterministic, fast, and built in every configuration** with a regression `main`
  that replays fixed inputs.
- **Write against `LLVMFuzzerTestOneInput`**: libFuzzer is in maintenance, and AFL++, honggfuzz
  and Centipede run the same targets.
- **Every finding becomes a corpus entry and a regression input.**

### Safety of the tools themselves

- **Cores, minidumps and recordings contain memory**: keys, credentials, customer data. Store and
  share them as secrets.
- **Never run `ldd` on an untrusted binary** (ldd(1) says so); use `objdump -p` or `readelf -d`.
- **`gdbserver` has no authentication**: tunnel it through ssh.
- **Machine-wide settings** (`core_pattern`, `ptrace_scope`, `perf_event_paranoid`, coredump
  limits, registry keys) are the administrator's: describe the change, do not make it.

## 4. Common mistakes

| Mistake | What goes wrong | Correct form |
|---|---|---|
| reading the crash site of a heap corruption for hours | the damage was done earlier, elsewhere | ASan; or `rr`, `watch -l`, `reverse-continue` |
| `record` before `run` in GDB | recording needs a running process | `start`, then `record` |
| `target record-full` typed as a command | not a command | `record full`, `record btrace` |
| UBSan in CI without `-fno-sanitize-recover=all` | reports scroll by, the job is green | add the flag |
| `-fsanitize=undefined,integer` or `unsigned-integer-overflow` on GCC | Clang-only checks | GCC: `undefined` plus `float-cast-overflow`, `bounds-strict` as wanted |
| `-fsanitize=gwp-asan` | no such option | GWP-ASan comes with the allocator (Scudo, TCMalloc) |
| expecting ASan to see `v.data()[size]` on libstdc++ | not annotated by default | `-D_GLIBCXX_SANITIZE_VECTOR`, everywhere |
| waiting for a core from an ASan run | cores are disabled by the run-time on 64-bit | `abort_on_error=1:disable_coredump=0` |
| TSan under GDB fails to start | GDB disabled ASLR | `set disable-randomization off` |
| `strace -p` on a latency-critical process | two stops per system call | `perf trace`, or accept the outage knowingly |
| `gcore` on a 60 GiB process in the flow | stopped for the whole write | take it out of the flow first; `MADV_DONTDUMP` on bulk data |
| core present, binary rebuilt "from the same commit" | different build, different addresses | the archived binary with the same build ID |
| a catch-all in `main` that logs and exits | the stack of the `throw` is gone | let it terminate and dump core |
| `std::stacktrace` or `printf` in a signal handler | not async-signal-safe: deadlock or a second crash | `backtrace_symbols_fd` after a warm-up call, on an alternate stack |
| keeping `-fno-strict-aliasing` because "it fixed it" | the defect stays; hot loops lose an optimisation | find the access with TypeSanitizer or review, fix it |
| a sleep to "fix" a race | the window moved | ownership: a lock, a hand-off, or an atomic |
| a fuzz target that only checks for crashes | logic errors pass | properties and a model |
| a fuzz buffer that is written and never read | the optimiser deletes the store and the overflow | use what the target computes |
| trusting a debugger map from memory | wrong commands | `references/lldb-windbg-visual-studio.md` |

## 5. Proof to keep

| Claim | Evidence |
|---|---|
| The cause is known | a mechanism from cause to symptom with values from the core, recording or report |
| The fix works | the reproduction fails before and passes after; reverting brings it back; for an intermittent failure, the run counts |
| It stays fixed | a regression test that runs under the sanitizer for that class |
| Releases are debuggable | a drill: kill a canary with `SIGABRT`, fetch the core, open it with the archived symbols by build ID |
| The decoder is robust | fuzz targets with properties, the corpus replayed on every change, a scheduled campaign |
| The hot path is unaffected | latency percentiles of the release build before and after, when the fix touched it |

## 6. Trade-offs to state

- **Sanitizers find what the tests execute.** They do not replace tests, and each has documented
  blind spots; two or three configurations cost build and CI time.
- **`rr` is Linux, x86-64 or selected AArch64, with a visible PMU, single-core**; where it does
  not run, the fallback is cores, flight recorders and deterministic replay harnesses, which must
  be built before the incident.
- **Debug information is large** and has to be archived and served; split DWARF and compression
  move the cost, they do not remove it.
- **Hardening and trap-mode checks in production cost instructions on the hot path.** The number
  is a measurement on your workload; so is the cost of not having them.
- **A crash handler runs in a broken process.** The kernel's core dump is more reliable than
  anything done in-process.
- **Platform reach.** Linux is covered in depth; Windows in outline from Microsoft's
  documentation; macOS only where LLDB and the sanitizer documentation mention it.

## Related skills

- `.claude/skills/cpp-testing/SKILL.md`: test structure, sanitizer and coverage builds in CMake, the
  short fuzzing introduction.
- `.claude/skills/cpp-build-tooling/SKILL.md`: warnings, hardening flags, presets for sanitizer
  configurations.
- `.claude/skills/cpp-compilers-codegen/SKILL.md`: what the optimiser assumes, reading assembly, LTO.
- `.claude/skills/cpp-lock-free-concurrency/SKILL.md`: memory orderings, verification tools for
  lock-free code.
- `.claude/skills/cpp-memory-allocators/SKILL.md`: allocators, poisoning, leaks versus retention.
- `.claude/skills/cpp-profiling-observability/SKILL.md`: where the time goes, latency percentiles,
  flight recorders and tracing in production.
- `.claude/skills/cpp-security-hardening/SKILL.md`: hardening that stays on in production, fuzzing
  for security.
- `.claude/skills/cpp-os-kernel-tuning/SKILL.md`: machine-wide settings such as
  `perf_event_paranoid` and CPU isolation, and how to propose changing them.
- `.claude/skills/low-latency-hpc-engineering/SKILL.md`: measurement of latency and its causes.
- `.claude/skills/advanced-cpp-engineering/SKILL.md`: defect taxonomy and design-level prevention.
