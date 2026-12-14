#!/usr/bin/env bash
# PostToolUse (Bash): after a test run, tell Claude plainly when no test ran or which tests failed.
# An empty run is the result most easily mistaken for a pass (the testing rules):
#   - CTest reports success when it finds no tests, unless --no-tests=error is given;
#   - libtest (cargo test) reports success when every test binary runs zero tests: a filter that
#     matches nothing, a misplaced #[cfg(test)]. cargo-nextest needs no help: since 0.9.85 it fails
#     a run that finds no tests by default.
# A passing run adds nothing. A command that runs both tools gets both results.
# Reads only the tool's own output. Never blocks: the command has already run.

source "$(dirname "$0")/lib/kit-mode.sh"
stands_down "$0" && exit 0

source "$(dirname "$0")/lib/hook-input.sh"
HOOK_INPUT=$(cat)
COMMAND=$(hook_field "$HOOK_INPUT" command)

# Which runs this is, by the command's words: `ctest` (also as a path, /usr/bin/ctest), or `cargo`
# together with `test`. The output must also look like that tool's before anything is said.
IS_CTEST=0
IS_CARGO=0
[[ "$COMMAND" =~ (^|[^[:alnum:]_-])ctest([[:space:]]|$) ]] && IS_CTEST=1
[[ "$COMMAND" =~ (^|[^[:alnum:]_-])cargo([[:space:]]|$) && "$COMMAND" =~ (^|[[:space:]])test([[:space:]]|$) ]] && IS_CARGO=1
((IS_CTEST || IS_CARGO)) || exit 0

# The output as text: JSON escapes for newline, tab and quote turned back into characters.
OUTPUT=$(printf '%s' "$HOOK_INPUT" | awk '{ gsub(/\\n/, "\n"); gsub(/\\t/, "\t"); gsub(/\\"/, "\""); print }')

MESSAGE=""
add() { MESSAGE="${MESSAGE:+$MESSAGE }$1"; }

if ((IS_CTEST)); then
  if printf '%s\n' "$OUTPUT" | grep -q 'No tests were found'; then
    add "CTest found no tests: this run checked nothing. Check that the test targets are built and registered with add_test or gtest_discover_tests, that the preset or --test-dir points at the build tree, and that no -R/-L filter excludes everything. Run with --no-tests=error so an empty run fails."
  else
    SUMMARY=$(printf '%s\n' "$OUTPUT" | grep -oE '[0-9]+% tests passed, [0-9]+ tests? failed out of [0-9]+' | tail -1)
    FAILED=$(printf '%s\n' "$SUMMARY" | sed -n 's/.*, \([0-9][0-9]*\) tests\{0,1\} failed.*/\1/p')
    if [[ -n "$FAILED" && "$FAILED" != 0 ]]; then
      NAMES=$(printf '%s\n' "$OUTPUT" | awk '
        /The following tests FAILED:/ { inlist = 1; next }
        inlist && /^[[:space:]]*[0-9]+ - / { sub(/^[[:space:]]+/, ""); print; next }
        inlist { exit }' | head -20)
      PART="CTest: $SUMMARY."
      [[ -n "$NAMES" ]] && PART="$PART Failed: $(printf '%s' "$NAMES" | paste -sd ';' -)."
      add "$PART Rerun one with: ctest --test-dir <build> -R '<name>' --output-on-failure. Fix the cause in the code; do not disable or loosen the test."
    fi
  fi
fi

if ((IS_CARGO)); then
  # "running N tests" once per test binary and doc-test run; "test result: ok|FAILED. P passed; F failed; ..."
  RUNS=$(printf '%s\n' "$OUTPUT" | grep -cE '^running [0-9]+ tests?' || true)
  TOTAL=$(printf '%s\n' "$OUTPUT" | sed -n 's/^running \([0-9][0-9]*\) tests\{0,1\}.*/\1/p' | awk '{ s += $1 } END { print s + 0 }')
  FAILED=$(printf '%s\n' "$OUTPUT" | sed -n 's/^test result: FAILED\. [0-9][0-9]* passed; \([0-9][0-9]*\) failed;.*/\1/p' | awk '{ s += $1 } END { print s + 0 }')
  if ((RUNS > 0 && TOTAL == 0)); then
    add "cargo test ran $RUNS test binaries and no test at all: this run checked nothing. Check the test name filter, that the tests are in a #[cfg(test)] module or in tests/, and the package or target selected."
  elif ((FAILED > 0)); then
    # The list libtest prints last: "failures:" followed by one indented name per line.
    NAMES=$(printf '%s\n' "$OUTPUT" | awk '
      /^failures:$/ { names = ""; inlist = 1; next }
      inlist && /^    [^ ]/ { sub(/^    /, ""); names = names (names == "" ? "" : "; ") $0; next }
      inlist && /^$/ { if (names != "") { last = names }; inlist = 0 }
      END { if (inlist && names != "") last = names; print last }')
    PART="cargo test: $FAILED test(s) failed."
    [[ -n "$NAMES" ]] && PART="$PART Failed: $NAMES."
    add "$PART Rerun one with: cargo test <name> -- --exact --no-capture (Rust 1.88 or later; older toolchains: --nocapture). Fix the cause in the code; do not ignore or loosen the test."
  fi
fi

[[ -z "$MESSAGE" ]] && exit 0
printf '{"hookSpecificOutput":{"hookEventName":"PostToolUse","additionalContext":%s}}\n' "$(json_string "$MESSAGE")"
exit 0
