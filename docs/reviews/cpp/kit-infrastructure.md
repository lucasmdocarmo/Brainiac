# Review log: kit infrastructure (everything that is not a skill)

## Final revision (2026-11-30)

Second, independent pass over the files of the kit that are not skills, read start to end:
`kit/.claude/braniac/BRANIAC.md`, the eleven rules, `kit/.claude/hooks/README.md`, the decision
records, `kit/.claude/fixes/`, the eleven commands and nine agents, the three templates, the Copilot
and Cursor pointer files, and the root documents `README.md`, `AGENTS.md`, `CHANGELOG.md` (0.4.0
entry), `docs/roadmap.md`, `docs/source-review.md` and `THIRD-PARTY-NOTICES.md`. The hook scripts and
the skills were read to check what these files say about them, and not edited.

### Changes

| File | Was | Now | Source |
|---|---|---|---|
| `BRANIAC.md`, git section | "Claude Code asks for approval before any `git` command" | the `Bash(git:*)` ask rule matches Bash commands written as `git ...` (also inside compound commands); `/usr/bin/git`, `bash -c 'git ...'` and git through the PowerShell tool are not matched, so the written rule still governs | code.claude.com/docs/en/permissions ("Compound commands", "What a Bash rule doesn't match", PowerShell rules), read 2026-11-30 |
| `BRANIAC.md`, installing section | "The `pre-bash-guard.sh` hook blocks the commands above that reach outside the repo" | names what it blocks, points to the hook README, and says it blocks neither `sudo` nor system package managers and does not read PowerShell commands | `pre-bash-guard.sh` read in full; probed: `sudo apt install`, `apt-get install`, `winget install` exit 0, `sudo make install`, `vcpkg integrate remove` exit 2 |
| `BRANIAC.md`, foundation 1 | reading an uninitialised value listed as undefined behaviour without a version | adds that the C++26 draft makes it erroneous behaviour for automatic variables, still a bug | eel.is/c++draft [basic.indet] p1 and p2; `cpp-standards/references/cpp26.md` |
| `BRANIAC.md`, foundation 5 | `cpp-standards` skill followed by the rule's path | the skill's path, then the rule's | `eng/check-kit.sh` (paths) |
| `BRANIAC.md`, "Commands" | `ctest --preset <name> --output-on-failure` (an empty run passes); `cmake --list-presets` said to list the names | `--no-tests=error` added; `--list-presets=all` lists every kind, plain `--list-presets` only configure presets | cmake(1) and ctest(1), CMake 4.5.1 documentation; ctest(1) 3.16 and 3.17 pages (`--no-tests` and `--repeat` first appear in 3.17) |
| `BRANIAC.md`, notes | `--no-tests=error` without a version; MSVC "supports `/fsanitize=address` only" | CMake 3.17 for `--no-tests`, 3.20 for `--test-dir` and test presets; the command-line option overrides a preset's `noTestsAction`; MSVC has, of these sanitizers, ASan only (it also has `/fsanitize=fuzzer` and `kernel-address`); `/ZI` named as Edit and Continue | `CTEST_NO_TESTS_ACTION` page (CMake 4.5.1); learn.microsoft.com `/fsanitize` and "AddressSanitizer known issues" |
| `rules/coding-style.md` | ES.20 rationale "undefined behaviour up to C++23" | adds the C++26 draft's erroneous behaviour for automatic variables only, and that memory from `new` keeps the old rule | eel.is/c++draft [basic.indet] |
| `rules/coding-style.md` | "Plain `auto` always copies" | deduces a value type, so it copies from an lvalue (a prvalue initialiser is not copied) | cppreference "Copy elision": since C++17 an object initialised from a prvalue of its own type is initialised directly, with no copy or move |
| `rules/coding-style.md` | SF.7 cited for "namespace scope" | SF.7 for global scope, "nor inside a namespace there" as the kit's addition | C++ Core Guidelines SF.7 title in `cpp-coding-standards/SKILL.md` |
| `rules/error-handling.md` | "a destructor, a deallocation function, `swap` or a move operation (E.16)" | E.16 cited for destructor, deallocation and `swap`; move operations stated without that number (E.16 covers only exception-type copy and move construction) | E.16 title in `cpp-coding-standards/SKILL.md` |
| `rules/error-handling.md` | "With `-fno-exceptions`, libstdc++ calls `abort()` at the point where it would have thrown" | the failure ends the program: `abort()` where the library's own `__throw_*` path is compiled without exceptions, or a throw from the compiled library with no handler, which is `std::terminate` | libstdc++ manual, "Exceptions", "Doing without"; `code-reviewer-cpp/references/exception-safety.md` (tested on GCC 16.2 and Clang 23.1) |
| `rules/security.md` | "Sanitizers are for tests, not for production builds" | sanitizer builds are for tests; what may ship (UBSan trap mode for signed overflow, Clang CFI) is a separate, measured decision | `cpp-security-hardening/SKILL.md` section 1 and `references/input-handling.md` (trap mode) |
| `rules/security.md` | clang-tidy check names "differ little between versions" | in clang-tidy 23.1 every `cert-*` name is an alias of a check in another group | releases.llvm.org/23.1.0 clang-tidy check list: no `cert-` check in the main table, 42 in the alias table; `clang-analyzer-security.insecureAPI.strcpy` and `.gets` listed |
| `rules/testing.md` | preset form `ctest --preset <name> --output-on-failure` in the rule that says an empty run must fail | `--no-tests=error` added | ctest(1) |
| `rules/testing.md` | one DON'T item that also said "and pass `-fno-sanitize-recover=all`" (reads as "don't pass") | split into a DON'T (no ASan with TSan) and a DO (`-fno-sanitize-recover=all`), each with its rationale | wording |
| `rules/performance.md` | growth "moves every element" | moves, or copies when the move constructor is not `noexcept` and the type is copyable | cppreference `std::vector::push_back` (strong guarantee; the throwing move is used only when the type is not CopyInsertable); `code-reviewer-cpp/references/hot-path-review.md` part A |
| `rules/hot-path.md`, `rules/cpp-standard.md` | skills named without their path | `.claude/skills/<name>/SKILL.md` paths | REVISE.md item 6; `eng/check-kit.sh` |
| `hooks/README.md` | file protection listed `conan.lock` as the only lockfile | adds `package-lock.json`, `yarn.lock`, `pnpm-lock.yaml`, which the script also blocks | `protect-sensitive-files.sh`; probed, exit 2 for each |
| `hooks/README.md` | shared-cache list | adds `~/.conan`, `~/Library/Caches/ccache`, `~/AppData/{Local,Roaming}/{vcpkg,ccache}`, `$VCPKG_DOWNLOADS`, which the script also matches | `is_shared_cache` in `pre-bash-guard.sh`; probed, exit 2 |
| `hooks/README.md` | wrappers `sudo/env/command/nohup`; follows `bash -c`, `$(...)`, `xargs`, `find -exec` | adds `doas`, `exec`, the other shells, backticks and `timeout`, as the script does | `check_segment`, `check_wrapper` in `pre-bash-guard.sh` |
| `hooks/README.md` | git ask rule "before any `git` command" | Bash commands written as `git ...`; both the rule and the guard match text and cover the Bash tool only; names two forms the guard does not stop (`git push origin +main`, `git restore .`) | Claude Code permissions page; probed, both exit 0 |
| `knowledge/decisions/007-command-word-guard.md` | referred to ADR-006, which this kit does not have; `.github/scripts/test-hooks.sh` with a windows-latest CI job and shellcheck; "~250ms" and "~15ms"; "faster ... with no subprocesses" | ADR-006 reference removed; `eng/test-hooks.sh` in the kit repo, run by the maintainer; the upstream's 7 s figure attributed to it, and this kit's own measurement (below) with its method; parsing in one bash process, with `sed` still used when `jq` is absent; `doas` in the wrapper list; the known gaps named | the kit repo has no `.github/` and no ADR-006; measurement below; `pre-bash-guard.sh` |
| `commands/cpp-validate.md` | "a report inside an uninstrumented dependency may be false" | synchronisation inside uninstrumented code is invisible to TSan, which gives false reports in the instrumented code and missed races (an access in uninstrumented code is never reported) | Clang ThreadSanitizer documentation as quoted in `cpp-testing/references/coverage-sanitizers-fuzzing.md` and `cpp-debugging/references/sanitizers-ub-threads-realtime.md` |
| `commands/cpp-security-review.md` | rules for the run did not repeat the billing rule (`cpp-review.md` does) | "No Claude API" added | `BRANIAC.md` |
| `commands/cpp-debug.md`, `cpp-refactor.md`, `agents/cpp-debugger.md`, `agents/cpp-test-engineer.md` | `ctest ... -R '<pattern>'` without `--no-tests=error`; "(CMake 3.17 or later)" on a line that also uses `--test-dir` | `--no-tests=error` on every filtered run (a pattern that matches nothing otherwise passes); `--repeat` 3.17, `--test-dir` 3.20 | ctest(1) 4.5.1: `--no-tests` applies "when the given arguments exclude all tests" |
| `commands/cpp-benchmark.md`, `cpp-optimize.md` | Google Benchmark's `tools/compare.py` with no prerequisite | it needs SciPy; installing it is the user's decision | Google Benchmark `docs/tools.md` |
| `commands/cpp-review.md`, `cpp-refactor.md` | ABI reference without a section; no API reference | `abi-and-calling-conventions.md` section 6 ("Keeping a C++ ABI stable", the table of changes that break callers); `cpp-design-architecture/references/api-abi-boundaries.md` added for API and ABI design | the two files, read |
| `agents/cpp-architect.md` | "Is p99 of the whole path treated as more than the sum of the stages' p99?" (wrong in general) | is the whole path's p99 measured end to end rather than added up; percentiles do not add (below the sum for independent stages, approaching it when they are slow together) | `low-latency-hpc-engineering/references/latency-budgets-and-tails.md` section 8; quantiles are monotone, so the end-to-end p99 is never below a stage's p99 |
| `agents/cpp-performance-analyst.md` | `perf report --stdio` / `perf script` "on a `perf.data` file the caller names" (both read `./perf.data` by default) | `perf report -i <file> --stdio`, `perf script -i <file>` | perf-report(1), perf-script(1) on man7.org |
| `CLAUDE.md.template` | `ctest --preset {{PRESET}} --output-on-failure` | `--no-tests=error` added | ctest(1) |
| `README.md` | skills with "every example compiled"; hooks list without the compaction hook | examples compiled through Compiler Explorer (MSVC where portable), with the logs listing what could not be compiled; the compaction hook and the hook README added | the "not compiled" sections of `docs/reviews/*.md`; `hooks/hooks.json` |
| `AGENTS.md` | "Cargo 1.97 or later" as a version example (a Rust-kit leftover); "Where a toolchain is installed, compile the example" | "GCC 14 and later"; compile every example, through Compiler Explorer when no toolchain is installed, and say why when one could not be compiled | BRIEF.md "Compiling examples" |
| `docs/roadmap.md` | "Compiling skill examples ... need the C++ toolchain installed on the maintainer's machine" | examples were compiled through Compiler Explorer without a local toolchain; a starter project will need one; phase 3 row names the final revision | the review logs |
| `docs/source-review.md` | coverage table: `cpp-stl`, `cpp-testing`, `cpp-build-tooling` "proposed"; debuggers, profilers, binaries "proposed after phase 3"; "Still open" paragraph | each row names the skill that now covers it, with its release; "What followed" says where debuggers, profilers, binaries and linkers, modules and coroutines are covered, and that coroutines have no skill of their own | `kit/.claude/skills/` listing and the files named |
| `THIRD-PARTY-NOTICES.md` | "content adapted from the project below ... its notice is reproduced here" above a table of two projects | two projects, both MIT; where each notice is reproduced (ECC's in `cpp-coding-standards/NOTICE.md`) | the two notices, read |
| `CHANGELOG.md` 0.4.0 | "most also under sanitizers" (not countable from the logs) | the logs list what was compiled, run and run under sanitizers; a "Final revision" bullet added | `docs/reviews/` |

### Re-verified and found correct

**Every pointer in the commands and agents** was opened and compared with the step that cites it.
Skill paths, reference files, assets and scripts all exist (`eng/check-kit.sh` checks backticked
`.claude/...` paths; relative `references/...` paths were checked by hand against the skill each
step loads). Section numbers and named sections, after today's skill revisions:
`code-reviewer-cpp/SKILL.md` (severity taxonomy, finding format with `Confirm`, routing table);
`hot-path-review.md` ("Severity for hot-path findings", "Reading the diff", parts A, B, C1 to C5);
`cpp-lock-free-concurrency/SKILL.md` sections 1 (order of preference), 2 (rules), 4 (how to see
it: the `perf c2c`, `perf trace`, `perf sched` commands), 5 (verify in order: argument, TSan,
stress with more threads than cores, GenMC or Relacy, benchmark against a mutex), 6 (mistakes);
`verification.md` sections 3 and 4; `cpp-security-hardening/SKILL.md` section 4 (the hot path) and
`security-review-checklist.md` sections 1 to 10 in the order the security command and auditor use;
`cpp-debugging/SKILL.md` sections 1 and 2 ("First tool by symptom"), "Sanitizers" (fences and
`-Wtsan`, `abort_on_error=1:disable_coredump=0`) and "Safety of the tools themselves" (`ldd`);
`concurrency-debugging.md` sections 1, 2 and 4; `core-dumps-and-debug-info.md` section 3;
`method-and-triage.md` section 4; `gdb-and-rr.md` (watchpoints, rr requirements);
`cpp-testing/SKILL.md` sections 1, 6 and 7; `benchmarks.md` "What makes a benchmark invalid";
`coverage-sanitizers-fuzzing.md` "Property-based testing"; `cpp-build-tooling/SKILL.md` sections 1,
5 and rule 6 (dependency headers as system headers); `cpp-standards/SKILL.md` section 4;
`cpp-memory-allocators/SKILL.md` section 2 and `allocation-cost-and-detection.md` section 3;
`cpp-profiling-observability/SKILL.md` "Benchmarking" and "Telemetry on a hot path";
`linux-perf.md` section 6; `latency-measurement.md` sections 2 to 7; `method-and-benchmarking.md`
sections 6 and 8; `investigation-playbook.md` part B; `microbenchmarking.md` sections 1 and 8;
`measuring-and-review.md` section 4; `perf-review-checklist.md` gate A;
`advanced-cpp-engineering/SKILL.md` "Contract A" and the doctrine sections;
`low-latency-hpc-engineering/SKILL.md` Contract C (modeling), the routing tables and the six
bottleneck classes; `design-review-checklist.md` sections 1 to 7 in the order the architect lists;
`latency_stats.py` options `--compare`, `--unit`, `--correct-co`, `--interval`;
`codebase-inventory.sh` takes `[repo_root]`, runs no git and writes nothing.

**Tool commands and options**, against the manuals read today:

- CMake 4.5.1: `--preset`, `--build --preset`, `--parallel`, `--target`, `--` to the native tool,
  `--install --prefix`, `--list-presets=all`, `-S`/`-B`/`-G`; `CMAKE_COMPILE_WARNING_AS_ERROR` 3.24;
  `CMAKE_EXPORT_COMPILE_COMMANDS` Makefile and Ninja generators only; `Release` is `-O3 -DNDEBUG`
  and `RelWithDebInfo` `-O2 -g -DNDEBUG` for GNU-style compilers (`Modules/Compiler/GNU.cmake`).
- CTest: `--no-tests` and `--repeat until-fail` from 3.17 (absent from the 3.16 manual, present in
  3.17), `--test-dir` 3.20, `-R`, `--output-on-failure`; command-line `--no-tests` wins over
  `CTEST_NO_TESTS_ACTION` and a preset's `noTestsAction`; the summary strings the test-summary hook
  reads ("No tests were found!!!", "tests failed out of", "The following tests FAILED:") in
  `cmCTestTestHandler.cxx` ("tests" is always plural there).
- Ninja `-k 0` (0 means no limit, `ninja.cc`); GNU make `-k` (make(1)).
- clang-format: `--dry-run`, `--Werror`, `-i`, `--lines=<start>:<end>`, `--fallback-style=none`.
- clang-tidy 23.1: `-p`, `--checks`, `--list-checks`, `--fix`; every check name the rules and the
  security command use is in the 23.1 list; `bugprone-unsafe-functions` reports only `gets` and
  `asctime` replacements without Annex K.
- Sanitizers: ASan, TSan and MSan exclusive; `-fno-sanitize-recover=all`; MSVC: ASan only among
  them, incompatible with `/RTC`, incremental linking and Edit and Continue.
  ThreadSanitizer does not model `atomic_thread_fence`: compiler-rt `tsan_interface_atomic.cpp`,
  `OpFence::Atomic` is `__sync_synchronize()` with "FIXME(dvyukov): not implemented".
- perf: `perf c2c record [<options>] -- [<record options>] <command>` and `-u/--all-user`
  (perf-c2c(1)); `perf trace -s -p <pid> -- sleep 10` traces the pid and stops when `sleep` exits
  (`builtin-trace.c`: `forks = argc > 0`, maps built from the `-p` target, `sighandler_chld` sets
  `done` for the workload's pid); `perf report -i`, `--stdio`, `--no-children`; `perf script -i`.
- gdb: `watch -l` (`-location`), `$_siginfo`, `-batch -ex`. heaptrack_print takes the file as a
  positional argument (`p.add("file", -1)`), `-F` flame graph, `-n` peak limit.
- Google Benchmark: `--benchmark_min_time=<t>s` or `<n>x`, `--benchmark_repetitions`,
  `--benchmark_format`, `--benchmark_out` (JSON by default), `--benchmark_filter`;
  "***WARNING*** Library was built as DEBUG" printed under `#ifndef NDEBUG` (`src/reporter.cc`);
  `compare.py` modes and JSON inputs (`docs/tools.md`). GoogleTest `--gtest_repeat`,
  `--gtest_shuffle`, `--gtest_break_on_failure` (`docs/advanced.md`).
- Git, in the review commands: the `A...B` and `git diff HEAD` semantics and `--untracked-files=all`
  as stated; `git diff --output=<file>` is the writing option the commands exclude.

**Rules against the skills and FACTS.md**: the `std::function` and small-string buffers
(`hot-path.md` defers to `hot-path-review.md`, which matches FACTS.md), the 64-byte line on x86-64
(`cpp-computer-architecture/references/memory-hierarchy.md`), `hardware_destructive_interference_size`
and `-Winterference-size`, the sanitizer facts, CTest's empty run, the hardening flags
(`-fhardened` GCC 14+, GNU/Linux only; `_FORTIFY_SOURCE` needs `-O1` or more), `gets` removed in
C++14, path joining with `/`. Every C++ Core Guidelines number in the rules and BRANIAC.md is in the
verified list of `cpp-coding-standards/SKILL.md` except F.48, which was checked against the
Guidelines today ("Don't return `std::move(local)`") and kept.

**Safety, per file**: every command states its git position (none, or for the two review commands
only the listed read-only commands with `--git`, never when started by the agent itself); no
command or agent installs, publishes, changes host settings or calls the Claude API; the four
read-only agents (`cpp-code-reviewer`, `cpp-security-auditor`, `cpp-architect`,
`cpp-performance-analyst`) have `disallowedTools: Write, Edit, NotebookEdit, Agent` and allow Bash
only for reading; the five editing agents disallow `Agent`; every agent restates the git, billing,
publishing and hook rules; model aliases only; no `hooks`, `mcpServers` or `permissionMode` in agent
files; no `name` in command files; descriptions are 470 to 650 characters.

**Root documents**: 23 skills, 11 rules, 9 agents, 11 commands, 9 hook scripts (as
`eng/check-kit.sh` counts them) match `README.md`, the CHANGELOG and the roadmap; the README skill
table lists all 23 once.

### Compiled and measured on 2026-11-30

- The C++ blocks of `BRANIAC.md` (a declaration, completed with a definition and `main`) and of
  `rules/security.md` (the parsing DO and DON'T pair, the size check), wrapped into full programs:
  3 programs on GCC 16.2, Clang 23.1 and MSVC 19.51 (`-std=c++20 -Wall -Wextra -Wpedantic -Werror`,
  MSVC `/std:c++20 /W4 /WX /permissive- /EHsc`), run on GCC and Clang: 9 compilations, 6 runs,
  0 failures.
- `pre-bash-guard.sh`, three runs each on Windows 11 with Git Bash and no `jq`, wall time of the
  script with the JSON payload on stdin: a 24 KB command about 1.6 s, a short build-and-test command
  about 0.3 s. Now in ADR-007.
- `bash eng/test-hooks.sh`: 112 cases pass; `bash eng/check-kit.sh`: OK.

### Problems found outside these files (not edited)

Skills:

- `low-latency-hpc-engineering/references/latency-budgets-and-tails.md`, the budgeting steps:
  "Budget the mean by addition and the tail by the maximum". Stage latencies are non-negative, so the
  end-to-end p99 is never below the largest stage p99: a tail budget set "by the maximum" is a lower
  bound, not a budget. It also disagrees with the same file's section 8 (the p99 of the sum
  approaches the sum when stages are slow together). Suggest: budget each stage, check the
  end-to-end tail against the sum as a planning figure, and measure end to end.
- `cpp-coding-standards/SKILL.md` lacks F.48 ("Don't return `std::move(local)`"), which
  `rules/performance.md` cites, and C.66 ("Make move operations noexcept"), which
  `cpp-design-architecture/references/error-strategy.md` lists among its sources. Both are Core
  Guidelines rules; adding them to the verified table keeps the "only from the verified list" rule
  of the review commands true.

Hook scripts and settings:

- `pre-bash-guard.sh` lets through `git push origin +main` (a force push through a `+` refspec),
  `git push origin :main` (deletes a remote branch), `git restore .` (what `git checkout .` does,
  which is blocked) and `git branch -D`. Its `rm -rf` allowlist accepts any relative prefix, so
  `rm -rf ../build`, `rm -rf ../../other/build` and `rm -rf ~/build` pass (all probed, exit 0). Each
  fix needs a case each way in `eng/test-hooks.sh`.
- `.claude/settings.json` (and so the plugin install) asks only for `Bash(git:*)`. On Windows the
  PowerShell tool can run `git` without the ask rule; Claude Code's permission rules have the same
  shape for PowerShell, so `PowerShell(git *)` in `ask` would close it. `pre-bash-guard.sh` and
  `post-test-summary.sh` are wired to Bash only; a CTest run through PowerShell gets no summary.
- `inject-compact-context.sh`: its VERIFY line shows `ctest --output-on-failure` without
  `--no-tests=error`, the one flag the kit insists on.
- `claude-billing-guard.sh`, comment above `segments()`: "the same splitter as cloud-change-guard.sh";
  no such script exists in this kit (a leftover from the edition the hook came from). Comment only.

Repository:

- Three downloaded web pages sit at the repo root, outside `kit/` and `docs/`: `b192.html` (the
  Boost 1.92.0 release page, 312 KB), `hg.txt` (a Valgrind page, 57 KB) and `lf.html` (a boost.org
  page, 29 KB). They look like another reviewer's scratch files; `.gitignore` does not cover them.

### Left unconfirmed

Nothing in the files above. ADR-007's "about 7 s" for the old parser is the upstream project's own
measurement and is attributed to it, not restated as this kit's.

## Coordinator follow-up (2026-11-30): the problems this review reported outside its files

- **`pre-bash-guard.sh`**, made stricter (no rule loosened), each rule with cases both ways in
  `eng/test-hooks.sh` (112 to 135 cases): `git push` with a `+` refspec, a refspec with an empty source
  (`:branch`), `--delete`, `-d`, `--mirror` and `--prune` are blocked; `git restore` with `.` or `:/` is
  blocked unless the only mode is `--staged`; `git branch -D` and `--delete --force` are blocked; an
  `rm -rf` target with a `..` component, a leading `~` or a variable is never on the safe list. Allowed
  and tested: `git push -u`, `git push --dry-run`, `git push origin HEAD:refs/heads/x`,
  `git restore --staged .`, `git restore <file>`, `git branch -d`, `rm -rf ./libs/core/build`.
- **`settings.json`**: added the `PowerShell(git *)` ask rule. The permission documentation
  (code.claude.com, "Permissions", PowerShell) gives PowerShell rules the same shape as Bash rules.
  `BRANIAC.md` and the hooks README now describe both rules and what neither matches.
- **`inject-compact-context.sh`**: the verify line now has `--no-tests=error`.
- **`claude-billing-guard.sh`**: removed a comment that named a `cloud-change-guard.sh` this kit does
  not have (the billing guard has its own `awk` splitter).
- **Skills**: F.48 and C.66 added to `cpp-coding-standards`; the "budget the tail by the maximum" passage
  passed to the reviewer of `low-latency-hpc-engineering`.
- **Stray files** `b192.html`, `hg.txt`, `lf.html` (downloaded documentation pages left at the repo root
  by a reviewer) were moved out of the repository.

## Follow-up (2026-12-07)

- `hooks/README.md`: the sentence written on 2026-11-30 said the guard does not judge `/usr/bin/git` or
  `bash -c 'git ...'`. Wrong: the guard strips a leading path and follows `bash -c` (probed by the Rust
  kit's infrastructure review, exit 2). Only the ask rules miss those forms. Corrected as in the Rust kit.
- `knowledge/decisions/007-command-word-guard.md` still named the `+` refspec push and `git restore .` as
  forms that pass; both are blocked since 2026-11-30. Corrected.
