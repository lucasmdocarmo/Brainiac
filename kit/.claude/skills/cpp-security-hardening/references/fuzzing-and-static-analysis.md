# Fuzzing and static analysis as security strategy; formal tools in outline

Checked on 2026-11-30 against the Clang 23.1 static analyzer documentation (checker list,
"Command Line Usage: scan-build and CodeChecker", "Cross Translation Unit Analysis", "Taint
Analysis Configuration"), the GCC 16.2 manual and release notes (`-fanalyzer`), Microsoft Learn
(`/analyze`), the CodeQL CLI documentation and licence, the CBMC README, manual and releases, and
the Frama-C and Frama-Clang pages. The analyzer results quoted were produced on Compiler Explorer
with Clang 23.1; the example also compiles without warnings and runs on GCC 16.2 and MSVC 19.51.

The mechanics of writing and running fuzz targets (libFuzzer, AFL++, honggfuzz, FuzzTest,
corpora, dictionaries, triage) are in `.claude/skills/cpp-debugging/references/fuzzing.md`, and
the sanitizers they rely on in `.claude/skills/cpp-debugging/references/sanitizers-memory.md`.
The clang-tidy and cppcheck set-up is in
`.claude/skills/cpp-build-tooling/references/static-analysis-and-format.md` and
`.claude/skills/code-reviewer-cpp/references/static-analysis-toolchain.md`. This file decides
what to point those tools at, and what each kind of evidence is worth.

## 1. Start from the attack surface

List every place where bytes this process did not produce are interpreted, and rank them:

| Question | Raises the priority |
|---|---|
| Who can send the bytes? | anyone on a network > a partner > an operator > a developer |
| How much code interprets them? | variable-length fields, nested structures, compression, state machines |
| In what language and style? | hand-written C or C++ with pointer arithmetic, custom containers, `reinterpret_cast` overlays |
| What does a defect give the attacker? | write primitives and control flow > reads (leaks) > crashes (denial of service) |
| How often does it change? | code under active development regresses |

In a trading or market-data system the top of the list is usually the same: feed decoders,
order-entry session layers, recovery and replay files, configuration loaded from shared storage,
and any message accepted from another team's process over shared memory.

Each entry gets three things: a fuzz target with properties (section 2), a static-analysis
configuration that covers it (section 3), and an owner. A component that cannot be fuzzed
because it cannot be called in isolation is a design finding in itself.

## 2. Fuzzing for security, not just for crashes

- **The oracle decides what a run can find.** A fuzzer reports what the process detects. For
  security work the build should detect everything it cheaply can: ASan and UBSan with
  `-fno-sanitize-recover=all`, MSan in a separate build where the whole stack can be
  instrumented, the standard library's own checks (`_GLIBCXX_ASSERTIONS`, libc++ hardening
  `_LIBCPP_HARDENING_MODE_EXTENSIVE` or `_DEBUG`; `hardened-library-and-language.md`), and
  assertions on the parser's invariants.
- **Assert properties, not only survival**: a decoded message re-encodes to the same bytes; two
  implementations (yours and a reference, or a fast path and a simple one) agree; a rejected
  input leaves no partial state; every length and count in the result is within its declared
  limit. A differential target finds the parser bugs that never crash: the ones where two
  components disagree about what a message means.
- **Resource findings are security findings.** A timeout or an out-of-memory report is an input
  that costs the process more than it costs the sender. Bound work per message and treat the
  report as a defect (`input-handling.md` section 1, rule 7).
- **Measure what was reached.** A target that never gets past the checksum has fuzzed nothing.
  Build the target with source-based coverage and read which branches of the decoder the
  corpus reaches; add seeds or a dictionary for the rest.
- **Keep running it.** Every change replays the corpus and fuzzes briefly; long campaigns run on
  a schedule with the corpus stored between runs; every finding becomes a regression input.
- **Corpora can hold secrets.** A corpus seeded from production traffic is production data:
  store and share it accordingly.

What fuzzing does not give: proof of absence, coverage of code that needs state the target
cannot build, or detection of a defect that the oracle cannot see (a logic error with valid
memory accesses and no asserted property).

## 3. Static analysis for security

| Layer | Finds | Cost and limits |
|---|---|---|
| compiler warnings (`-Wall -Wextra`, `-Wformat=2 -Werror=format-security`, `-Wconversion`, Clang `-Wdangling`, `-Wunsafe-buffer-usage`) | format-string misuse, narrowing, dangling views, raw buffer access | free on every build; `compiler-linker-hardening.md` section 5, `hardened-library-and-language.md` sections 6 and 7 |
| clang-tidy (`bugprone-*`, `cert-*`, `cppcoreguidelines-pro-*`, `clang-analyzer-*`) | patterns, banned functions, some path-sensitive defects | per translation unit; configured per `.claude/rules/cpp/security.md` |
| Clang Static Analyzer (`clang --analyze`, scan-build, CodeChecker) | path-sensitive defects across functions in one translation unit; with cross-translation-unit analysis (CodeChecker, not scan-build) across files; taint from sources to sinks when the `optin.taint` checkers are enabled | minutes to hours on a large project; false positives need triage |
| CodeQL | data-flow queries over the whole program, including taint tracking from sources to sinks; C and C++ up to C++23 per its language table, which marks C23 and C++23 support as beta | builds a database by observing the build; its licence allows analysis of OSI-licensed code and academic research, and other use needs a GitHub licence |
| MSVC `/analyze` | the Microsoft analyzer, with SARIF output (`/analyze:log:format:sarif`) | Windows builds |
| GCC `-fanalyzer` | path-sensitive C defects, including `-Wanalyzer-tainted-*` warnings | the GCC 16.2 manual: "only suitable for use on C code"; the GCC 16 release notes: usable on simple C++ examples, "not likely to be usable on production C++ code" |

The Clang analyzer's taint support, measured on the program below (Clang 23.1):

<!-- test: gcc | -O2 -DCHECK_RANGE | exit 0 -->
```cpp
// C++20
// A number read from outside indexes a table. Build with -DCHECK_RANGE for the fixed version.
#include <cstddef>
#include <cstdio>
#include <cstdlib>

constexpr long table_size = 16;
int table[table_size];

int lookup(std::FILE* input) {
    char line[32];
    if (std::fgets(line, static_cast<int>(sizeof line), input) == nullptr) { return -1; }
    const long index = std::strtol(line, nullptr, 10);    // chosen by whoever writes the input
#if defined(CHECK_RANGE)
    if (index < 0 || index >= table_size) { return -1; }
#endif
    return table[index];
}

int main() {
    return lookup(stdin) > 0 ? 1 : 0;                       // no input here: fgets fails, nothing is read
}
```

| Analyzer options (with `--analyze -Xclang -analyzer-output=text`) | Result |
|---|---|
| defaults | no warning |
| `-Xclang -analyzer-checker=optin.taint` | no warning |
| `-Xclang -analyzer-checker=optin.taint -Xclang -analyzer-checker=security.ArrayBound` | "Potential out of bound access to 'table' with tainted index [security.ArrayBound]", with notes "Taint originated here" at `fgets` and "Taint propagated to the return value" at `strtol` |
| the same, `-DCHECK_RANGE` | no warning |
| the same, with the table as `std::array<int, 16>`, indexed through `data()` after a check against `size()` | still reported: a false positive |

What follows from the measurement:

- **Security checkers are opt-in.** Name the taint and bounds checkers explicitly; a default run
  did not report the defect. The taint sources, propagation rules and sinks can be extended with
  a YAML file (`optin.taint.TaintPropagation:Config`), which is how a project teaches the
  analyzer that its own `receive()` returns attacker data.
- **Expect false positives and decide how to record them.** The `std::array` variant shows the
  analyzer missing a check that the code does make. Suppress at the line, with the reason, and
  keep the suppression list reviewed; a tool whose findings nobody triages is switched off within
  months.
- **Start with a baseline.** On an existing code base, store the current findings and fail the
  build only on new ones; work the baseline down by component, attack surface first.

## 4. Formal tools, in outline

| Tool | What it does | Fit |
|---|---|---|
| CBMC (6.11.0, 2026-08-21) | a bounded model checker "for C and C++ programs": it unwinds loops up to a bound and checks every execution within it for out-of-bounds accesses (`--bounds-check`), pointer misuse (`--pointer-check`), signed and unsigned overflow, conversion errors, memory leaks and user assertions; `--unwinding-assertions` reports a bound that is too small instead of silently skipping paths | small, critical functions: a length computation, a bounds-checked reader, a ring-buffer index; harnesses written in C or simple C++ |
| Frama-C | analysis platform for C: abstract interpretation (Eva), deductive proof of ACSL contracts (WP). 34.0 was in beta on 2026-11-13 | C components with contracts |
| Frama-Clang | the C++ front end for Frama-C; its own page says it "is currently in an early stage of development", "known to be incomplete" | not for production C++ today |

A bounded proof says nothing beyond its bounds, and a proof of a function says nothing about a
caller that violates its precondition. Use these tools where a defect would be catastrophic and
the code is small enough to model, and keep fuzzing the rest.

## 5. What it means for a hot path

None of these tools runs in production, so none costs latency. Two connections remain:

- **The hot path's decoder is the first fuzz target.** It is the code that sees the most
  attacker-controlled bytes per second, and the code most likely to have been "optimised" by
  removing a check. Fuzz the exact function the hot path calls, built with the same
  optimisation level as production plus the sanitizers.
- **Analyzer findings about undefined behaviour are performance findings too.** A signed
  overflow or an out-of-bounds read is something the optimiser is allowed to assume away
  (`input-handling.md` section 2); fixing it can change the generated code, so rerun the
  benchmark after the fix.

## 6. A CI layout that holds up

| When | What runs | Fails the change when |
|---|---|---|
| every change | warnings as errors on the security set; clang-tidy on changed files; fuzz corpus replay under ASan and UBSan; a short fuzz run per target | any new warning or finding; any replay failure |
| nightly | Clang Static Analyzer (CodeChecker with cross-translation-unit analysis) with the taint and bounds checkers; long fuzz campaigns; MSan build | a new finding against the baseline |
| weekly or per release | CodeQL security queries; dependency scan (`supply-chain.md`); binary checks of the release artefacts (`compiler-linker-hardening.md` section 8) | a finding without a recorded decision |

## Sources

- Clang 23.1 documentation: "Available Checkers" (`security.ArrayBound`, `optin.taint.*`,
  `security.insecureAPI.*`), "Command Line Usage: scan-build and CodeChecker", "Cross Translation
  Unit (CTU) Analysis", "Taint Analysis Configuration";
  https://releases.llvm.org/23.1.0/tools/clang/docs/analyzer/
- GCC 16.2 manual, "Options That Control Static Analysis"; GCC 16 release notes
  (https://gcc.gnu.org/gcc-16/changes.html).
- Microsoft Learn: `/analyze` (Code analysis).
- CodeQL: "Supported languages and frameworks", CLI manual (`database create`,
  `database analyze`, `--format=sarif-latest`), GitHub CodeQL Terms and Conditions.
- CBMC: README, manual page, release 6.11.0 (https://github.com/diffblue/cbmc).
- Frama-C (https://frama-c.com/): home page news, "Kernel & Plugins", "Frama-Clang".
