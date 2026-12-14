# Log: cpp-testing

Written in phase 2 (facts checked 2026-11-26); this skill had no log of its own until the final
revision below. Files: `kit/.claude/skills/cpp-testing/SKILL.md` and six files under `references/`.

## Final revision (2026-11-30)

Second, independent pass: every file read in full; versions, flags, defaults and "since" statements
re-checked against the projects' own sources (release feeds, `docs/` folders and source files on
GitHub, the CMake 4.5.1 manual, the Clang 23.1 pages, the GCC 16.2 manual), and every C++ example
compiled and run again.

### Changes

| File | Was | Now | Source |
|---|---|---|---|
| `references/googletest.md` | `--gtest_fail_if_no_test_selected`: "no release note names the release that introduced it, so check `--help`" (an open item) | 1.18+, with its environment variable; the version is taken from the source: the flag is defined in `googletest/src/gtest.cc` at tag `v1.18.0` and not at `v1.17.0` | raw files of both tags on GitHub; `docs/advanced.md` (environment variable) |
| `references/cmake-ctest.md` | "The module notes that one process per test case means suite-level set-up runs once for each of them" (the `GoogleTest` module page says no such thing) | stated as the consequence it is: each discovered test runs as its own process with a `--gtest_filter`, so `SetUpTestSuite` runs once per test case | `GoogleTest` module page, CMake 4.5.1 (searched for "suite", "SetUp") |
| `references/cmake-ctest.md` | `--no-tests=error`: "The default on the command line is `ignore`" | without it, `ctest` prints "No tests were found!!!" and, outside script mode, exits with 0 (the documented default is `default`, which is not the same as `ignore`) | `ctest(1)`; `cmake-presets(7)` (`noTestsAction` values `default`, `error`, `ignore`); FACTS.md |
| `references/catch2.md` | `Catch::Approx`: "not symmetric; the documentation recommends the matchers" | adds that the documentation "strongly recommends against" it in new code and considers it deprecated | Catch2 `docs/comparing-floating-point-numbers.md` |
| `references/benchmarks.md` | no guidance on latency distributions | paragraph: the printed time is an average over iterations, repetitions aggregate means, a mean hides the stalls (worked example: one 50 µs stall in a million 100 ns iterations moves the mean by 0.05 ns); per-operation histograms with percentiles to p99.99 and the maximum (pointer to `cpp-profiling-observability`); `--benchmark_perf_counters` with a libpfm build or `perf stat`; steady-state properties proven by a counting `operator new` test | Google Benchmark `docs/user_guide.md` ("Average timings are then reported over the iterations run", `ComputeStatistics`, `--benchmark_perf_counters`), `docs/perf_counters.md` (`BENCHMARK_ENABLE_LIBPFM`) |
| `SKILL.md` | no hot-path rules | a short "Hot paths" group: allocation-counting tests, RealtimeSanitizer (Clang 20+), inputs that reach the slow cases, latency in benchmarks not in CI pass/fail | `.claude/rules/hot-path.md`; FACTS.md (RTSan in Clang 20+) |
| `SKILL.md` | related skills: `cpp-standards`, `advanced-cpp-engineering`, `code-reviewer-cpp` | adds `cpp-build-tooling`, `cpp-debugging`, `cpp-profiling-observability` by path | `eng/check-kit.sh` |
| `SKILL.md`, `googletest.md`, `catch2.md`, `cmake-ctest.md`, `benchmarks.md` | checked on 2026-11-26 | re-check date added | this log |

### Re-verified and found correct (in bulk)

- Release feeds and archives: GoogleTest 1.18.0 (2026-08-10) and 1.17.0 (2025-04-30); Catch2 3.16.1
  (2026-10-08); doctest 2.5.3 (2026-07-06); Google Benchmark 1.10.0 (2026-10-14). The tag commits in
  `cmake-ctest.md` (`063de7e9...` for googletest v1.18.0, `08092139...` for Catch2 v3.16.1) were
  re-read from the `comment=` header of each tag's source archive.
- GoogleTest: 1.17.0 notes (`--gtest_fail_if_no_test_linked`, `DistanceFrom`, C++17 minimum), 1.16.x
  the last C++14 branch; regular-expression engines (RE2 with Bazel and Abseil, POSIX extended on
  POSIX systems, `std::regex` ECMAScript otherwise, e.g. Windows); thread safety only where pthreads
  is available; `--gtest_list_tests` has no environment variable (`GTEST_DEFINE_bool_(list_tests,
  false, ...)` in `gtest.cc`).
- Catch2 `docs/`: thread-safe assertions opt-in from 3.9.0, non-experimental and named
  `CATCH_CONFIG_THREAD_SAFE_ASSERTIONS` in 3.12.0, message macros thread-safe from 3.10.0, `REQUIRE`,
  `FAIL` and `SKIP` only on the test's thread; random order by default since 3.9.0;
  `random-device` default seed; `TEST_CASE_PERSISTENT_FIXTURE` 3.7.0; `IsNaN` 3.3.2; `RangeEquals`
  3.3.0; random generators reproducible across platforms from 3.5.0 (floating point only between
  binaries doing the same arithmetic); vector matchers deprecated; special tags including
  `[!benchmark]`; `catch_discover_tests` options (`DISCOVERY_MODE` 3.4.0, `ADD_TAGS_AS_LABELS` 3.8.0,
  `SKIP_IS_FAILURE`) and the Apple Silicon `PRE_TEST` note, which also names `gtest_discover_tests`.
- doctest `faq.md`: assertion and logging macros usable from threads spawned by a test case,
  subcases only on the runner's thread. Google Benchmark `README.md`: usable from C++11, building it
  needs C++17.
- CMake 4.5.1: `enable_testing` must be at file scope, not in a function or `block()`; `TIMEOUT` 0
  means no timeout; `--schedule-random-seed` 4.1; `DISCOVERY_EXTRA_ARGS` 3.31; `TEST_LAUNCHER`
  honoured by `gtest_discover_tests` from 3.29; test-preset fields and precedence of
  `CTEST_NO_TESTS_ACTION` and `jobs`.
- Clang 23.1 pages: ASan (static executables unsupported, leak detection default on Linux and opt-in on
  macOS, container-overflow false positives when partly instrumented), TSan (static libc/libstdc++
  unsupported), source-based coverage (`%c` continuous mode only on Darwin; missing directories are
  created), LibFuzzer (Windows only with ASan). GCC 16.2 manual: `-fprofile-update` default with
  `-pthread`, TSan not combinable with ASan or LSan.
- Microsoft Learn: `/fsanitize=address` x86 and x64, incompatibilities.

### Compiled and run on 2026-11-30

Compiler Explorer, GCC 16.2 and Clang 23.1, `-Wall -Wextra -Wpedantic -Werror -pthread`, with the
library each block includes attached (googletest, catch2, doctest, benchmark: trunk), using the
skill's runner `scratchpad/testing/run-md.js`:

| File | Blocks | Runs | Failures |
|---|---|---|---|
| `SKILL.md` | 2 | 4 | 0 |
| `references/googletest.md` | 12 | 24 | 0 |
| `references/catch2.md` | 7 | 14 | 0 |
| `references/test-design.md` | 5 | 10 | 0 |
| `references/coverage-sanitizers-fuzzing.md` | 1 | 1 (libFuzzer with Clang; compiled only on GCC, which has no libFuzzer) | 0 |
| `references/benchmarks.md` | 1 | 2 | 0 |

Not executed: CMake, CTest, gcov, gcovr, lcov, `llvm-profdata`, `llvm-cov` and shell commands, as the
files say.

### Unconfirmed

None.

### For the coordinator

- No disagreement found with files outside this skill.
