# Changelog

## 0.4.1 (2026-12-07)

- **Bash guard, multi-line commands without jq.** Without `jq` (Git Bash on Windows has none) the guard
  read the command with `sed` and left the JSON escapes in it, so a multi-line command stayed one line
  with literal `\n`: a heredoc body was not recognised as data, and backticks inside it were read as
  command substitutions. A script fed through `node - <<'EOF'` that only mentioned a force push was
  blocked. The guard now decodes `\n`, `\t`, `\"`, `\/` and `\\` after the `sed` extraction, so both paths
  see the same command. Three new cases in `eng/test-hooks.sh` (138 in all): a heredoc body with
  backticks passes; a force push on a later line and an `rm -rf src` after a heredoc are still blocked.

## 0.4.0 (2026-11-30)

Round 3 and phase 3: the review items closed, the low-latency skills, the commands and agents.

- **Review items closed.** Every open item in the phase 2 review logs was verified against a primary
  source and kept, corrected or removed; what needs hardware is listed as such. Every table of numbers
  now cites its source, hardware and year (Intel's optimization manual, Agner Fog's tables, uops.info,
  vendor pages, papers), with the command that measures the same thing on the target; rows with no
  source were removed. `license: Proprietary` is gone from the skill headers. The house style of the
  maintainer's skills was aligned with `rules/coding-style.md`. One starter `.clang-tidy` remains
  (`code-reviewer-cpp/assets/`); `principal-dsa-cpp/references/big-tech-bar.md` is now
  `answer-expectations.md`.
- **New rule** `rules/hot-path.md`: no allocation, system call or blocking lock in the steady state,
  cache-friendly layout, static dispatch where the types are known, tail latency to p99.99 and the
  maximum.
- **Thirteen new skills**, each with a review log listing its sources, what was compiled and run, and
  the errors found in its inputs: `cpp-memory-allocators`, `cpp-lock-free-concurrency`,
  `cpp-low-latency-networking`, `cpp-compilers-codegen`, `cpp-computer-architecture`,
  `cpp-debugging`, `cpp-profiling-observability`, `cpp-os-kernel-tuning`, `cpp-security-hardening`,
  `cpp-embedded-baremetal`, `cpp-data-messaging`, `cpp-templates-generic-programming`,
  `cpp-design-architecture`. Inputs: primary documentation first, then the maintainer's book collection
  and the `low-level-dev-skills` pack as topic checklists (nothing copied; see each `NOTICE.md` and
  `THIRD-PARTY-NOTICES.md`). Examples were compiled and run on GCC 16.2, Clang 23.1 and MSVC 19.51
  through Compiler Explorer; each review log lists what was compiled, run and run under sanitizers,
  and what could not be compiled there.
- **New in older skills:** `code-reviewer-cpp/references/hot-path-review.md` (what to look for in a
  diff, why it costs, the command that proves it), `low-latency-hpc-engineering/references/hot-path-review-playbook.md`,
  and routing tables that send each topic to the skill that covers it in depth.
- **Commands** (`kit/.claude/commands/`): `cpp-review`, `cpp-security-review`, `cpp-validate`,
  `cpp-fix-build`, `cpp-hot-path-audit`, `cpp-optimize`, `cpp-benchmark`, `cpp-debug`,
  `cpp-feature`, `cpp-refactor`, `cpp-design`. Review commands read git only when given `--git`,
  and then only with read-only commands.
- **Agents** (`kit/.claude/agents/`): `cpp-code-reviewer`, `cpp-security-auditor`,
  `cpp-build-fixer`, `cpp-low-latency-optimizer`, `cpp-performance-analyst`,
  `cpp-concurrency-specialist`, `cpp-test-engineer`, `cpp-debugger`, `cpp-architect`.
- **Hooks:** `pre-edit-format-snapshot.sh` and `post-edit-format.sh` format an edited file with the
  repo's `.clang-format` only when it was formatted before the edit; `post-test-summary.sh` tells
  Claude when a CTest run found no tests or which tests failed. Covered by `eng/test-hooks.sh`.
- **Corrections found by the new work:** the BOLT recipe in the shared `compiler-internals.md` (GCC
  needs `-fno-reorder-blocks-and-partition`; `cdsort` replaces `hfsort+`); the C++20 volatile
  compound-assignment row (now settled from the standard's text); a ThreadSanitizer note on the
  fence-based seqlock; the MSVC `monotonic_buffer_resource::release()` caveat in `cpp-stl`.
- **Final revision (2026-11-30).** A second, independent reviewer read every file again, re-verified
  the riskiest claims against primary sources and re-compiled the examples it changed; the review
  logs have a section "Final revision (2026-11-30)", and `docs/reviews/kit-infrastructure.md` covers
  the rules, commands, agents, hook documentation and root documents. The most important corrections:
  fences do order plain accesses when a release fence and an acquire fence synchronize, and
  `load`/`store` do not accept `acq_rel`, and the exchange in Vyukov's MPSC `push` must be `acq_rel` (with
  `relaxed` the list can break on AArch64) (`cpp-lock-free-concurrency`); `par_unseq` forbids
  vectorization-unsafe calls such as locking, not allocation (`cpp-stl`, `cpp-standards`); `perf lock`
  sees kernel locks only, so user-space mutex contention is traced through futex waits and off-CPU
  profiles; `_GLIBCXX_ASSERTIONS` is on by default without optimisation from GCC 15, not 16; UDP may
  deliver a datagram twice, and the multicast receiver no longer reports a false gap when its hold
  window fills (`cpp-low-latency-networking`); the default throttling of real-time threads applies up
  to Linux 6.11 (`advanced-cpp-engineering`); libFuzzer's timeout exit code is 70 (`cpp-debugging`).
- **Also in the final revision:** example programs no longer hide calls with effects inside `assert`
  (they vanished under `NDEBUG`) or ignore results that report failure, as `rules/error-handling.md`
  requires. In the kit's own files, every `ctest` line now fails an empty or filtered-to-nothing run
  (`--no-tests=error`, preset form included); the git ask rule now covers the PowerShell tool too
  (`PowerShell(git *)`), and `BRANIAC.md` says what neither rule matches; the architect agent no
  longer treats stage percentiles as additive.
- **Final revision of the maintainer's skills** (`advanced-cpp-engineering`,
  `low-latency-hpc-engineering`, `code-reviewer-cpp`, `principal-dsa-cpp` and the nine shared
  references, still identical in all three copies): `sched_rt_runtime_us` described per kernel version
  (it throttles real-time tasks up to 6.11; from 6.12 the fair server keeps normal tasks running); a
  stage-by-stage tail budget is a lower bound, since percentiles do not add, and the end-to-end p99 must
  be measured; `perf lock` replaced by futex tracing and off-CPU profiling for user-space locks in five
  places; unconfirmed `AMDuProfCLI` commands replaced by the documented `perf` IBS route; the Zen 5 L3
  figure separated by part (32 MB without 3D V-Cache, 96 MB with it); the BOLT command aligned with
  BOLT's README; an open-addressing example that refused updates at its load limit fixed; the static
  analysis script now reports a tool's failed run instead of a clean one.
- **Bash guard made stricter** (`pre-bash-guard.sh`, 23 new test cases each way, 135 in all): force
  pushes through a `+` refspec, deleting remote refs (`--delete`, `-d`, `:branch`, `--mirror`,
  `--prune`), `git restore .` (unless only `--staged`), `git branch -D`, and `rm -rf` on a target with
  a `..` component, a leading `~` or a variable are now blocked.

## 0.3.0 (2026-11-26)

Phase 2: the maintainer's existing skills packaged and reviewed, three new skills, the language rules.

- New skills, written and verified from primary documentation, examples compiled and run on Compiler
  Explorer: `cpp-testing` (GoogleTest and GoogleMock, Catch2 v3, CTest, coverage, sanitizers, fuzzing,
  benchmarks), `cpp-stl` (containers, the invalidation tables, algorithms, ranges and views, strings
  and utilities, PMR) and `cpp-build-tooling` (target-based CMake, presets, vcpkg and Conan 2, warnings,
  hardening, clang-tidy and clang-format, build speed, modules, troubleshooting).
- Packaged and reviewed: `advanced-cpp-engineering`, `code-reviewer-cpp`, `low-latency-hpc-engineering`
  and `principal-dsa-cpp`. Every correction is logged with its source in `docs/reviews/`. Unsourced
  timings and percentages were removed; C++26 material is marked as draft; company and hiring-bar claims
  in `principal-dsa-cpp` were reworded as general guidance; scripts no longer print `sudo` lines or
  write outside the working directory. Each log states which files had a claim-by-claim check and which
  a read-through with spot checks.
- Always-loaded language rules: `coding-style.md`, `error-handling.md`, `testing.md`, `performance.md`.
- Not installed: five loose guide files from the maintainer's folder (`modern-cpp.md`, `templates.md`,
  `concurrency.md`, `memory-performance.md`, `build-tooling.md`). They match the reference files of a
  published community skill whose errors are listed in `docs/source-review.md`; their subjects are
  covered by the skills above.

## 0.2.0 (2026-11-25)

C++ standards support and the first three skills.

- `cpp-standards` skill: how to find and stay inside a repo's standard, feature-test macros, moving to
  a newer standard, and one reference per standard (C++11, 14, 17, 20, 23 and the C++26 draft) with
  language and library feature tables, compiler and library support, what was deprecated or removed,
  guidance and examples. Facts checked against cppreference and the GCC, Clang, Microsoft and ISO C++
  pages; every example compiled on GCC 16.2, Clang 23.1 and MSVC 19.51 through Compiler Explorer.
- `rules/cpp-standard.md`: always-loaded rule (find the standard, stay inside it, never change it as a
  side effect, C++26 is a draft).
- `cpp-coding-standards` skill: the C++ Core Guidelines by rule number, every number and title checked
  against the guidelines' source.
- `cpp-modern-idioms` skill: ownership, RAII, move semantics, templates, containers, lambdas, threads
  and error handling, each tagged with its standard.
- `docs/source-review.md`: review of ten outside C++ skill sources: licences, coverage, errors found,
  and the skills proposed next.
- `BRANIAC.md`: foundation 5 points at the standards skill; its example is now self-contained.

## 0.1.0 (2026-11-25)

Phase 1: the kit skeleton.

- `kit/.claude/braniac/BRANIAC.md`: safety rules (git, Claude API billing, publishing and machine-wide
  state), five foundations for C++, verification commands. Toolchain facts checked against the
  official documentation on 2026-11-25.
- Rules: `00-braniac.md` (precedence), `security.md`, `git-workflow.md`, `hooks.md`, `agents.md`.
- Hooks: `pre-bash-guard.sh`, `protect-sensitive-files.sh`, `claude-billing-guard.sh`,
  `inject-compact-context.sh`; wired in `settings.json` and `hooks/hooks.json`.
- Templates: `AGENTS.md.template`, `AGENTS.section.md.template`, `CLAUDE.md.template`, Copilot and Cursor
  pointer files.
- `eng/check-kit.sh` and `eng/test-hooks.sh`.
