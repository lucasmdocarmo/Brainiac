#!/usr/bin/env bash
# run-static-analysis.sh — orchestrates clang-tidy, cppcheck, and (if present)
# include-what-you-use over a project with a compile_commands.json, writes
# one log per tool and prints a finding count for each.
#
# Usage: ./run-static-analysis.sh <build_dir_with_compile_commands.json> [source_root]
#
# Each tool is skipped (not failed) if it isn't installed, since not every
# machine running this has every tool — see static-analysis-toolchain.md for
# what each layer catches. This script installs nothing, runs no git command
# and writes only into <build_dir>/code-review-analysis/. It reports and
# always exits 0 once the compilation database is found: it is not a CI gate.
#
# source_root (default ".") is used twice:
#   - as a directory: a .clang-tidy in it or in one of its parent directories
#     is the project's configuration and is left to clang-tidy to find; only
#     when there is none is the bundled starter file passed with -config-file;
#   - as the file argument of run-clang-tidy, which is a regular expression
#     searched in each path of compile_commands.json ("." matches every file,
#     "src/" every path that contains "src/").
#
# run-clang-tidy and iwyu_tool.py are Python scripts shipped with clang-tidy
# and include-what-you-use; they need a Python 3 interpreter. The -config-file
# option of run-clang-tidy exists since LLVM 15.

set -uo pipefail

BUILD_DIR="${1:?usage: run-static-analysis.sh <build_dir> [source_root]}"
SRC_ROOT="${2:-.}"

CDB="${BUILD_DIR}/compile_commands.json"
if [ ! -f "$CDB" ]; then
  echo "error: $CDB not found. Generate it with -DCMAKE_EXPORT_COMPILE_COMMANDS=ON." >&2
  exit 1
fi

OUT_DIR="${BUILD_DIR}/code-review-analysis"
mkdir -p "$OUT_DIR"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DEFAULT_CLANG_TIDY_CFG="$SCRIPT_DIR/../assets/clang-tidy-starter.clang-tidy"

# Succeeds when directory $1 or one of its parents holds a .clang-tidy file,
# which is where clang-tidy itself looks for the configuration of a source file.
has_project_config() {
  local dir
  dir="$(cd "$1" 2>/dev/null && pwd)" || dir="$(pwd)"
  while :; do
    [ -f "$dir/.clang-tidy" ] && return 0
    case "$dir" in
      / | "" | [A-Za-z]:/ | [A-Za-z]:) return 1 ;;
    esac
    dir="$(dirname "$dir")"
  done
}

echo "== Code Reviewer C++: static analysis =="
echo "compile_commands.json: $CDB"
echo "output dir: $OUT_DIR"
echo

# --- clang-tidy --------------------------------------------------------
RUNNER=""
command -v run-clang-tidy.py >/dev/null 2>&1 && RUNNER="run-clang-tidy.py"
[ -z "$RUNNER" ] && command -v run-clang-tidy >/dev/null 2>&1 && RUNNER="run-clang-tidy"

if [ -n "$RUNNER" ]; then
  CFG_ARG=()
  if ! has_project_config "$SRC_ROOT" && [ -f "$DEFAULT_CLANG_TIDY_CFG" ]; then
    echo "no .clang-tidy in $SRC_ROOT or its parent directories — using the bundled starter config for this run"
    CFG_ARG=(-config-file="$DEFAULT_CLANG_TIDY_CFG")
  fi
  echo "-- running clang-tidy --"
  # ${arr[@]+...}: before bash 4.4, expanding an empty array under 'set -u' is an
  # "unbound variable" error (bash CHANGES, bash-4.4-rc2, new feature 3a).
  "$RUNNER" -p "$BUILD_DIR" ${CFG_ARG[@]+"${CFG_ARG[@]}"} "$SRC_ROOT" > "$OUT_DIR/clang-tidy.log" 2>&1
  CT_STATUS=$?
  # A finding in a header is printed once per translation unit that includes it: count unique lines.
  CT_COUNT=$(grep -E '^.+:[0-9]+:[0-9]+: (warning|error): ' "$OUT_DIR/clang-tidy.log" | sort -u | wc -l | tr -d ' ')
  echo "clang-tidy: ${CT_COUNT:-0} distinct findings -> $OUT_DIR/clang-tidy.log"
  if [ "$CT_STATUS" -ne 0 ]; then
    # A failed run also yields a low count: say so instead of letting it read as a clean result.
    echo "  note: $RUNNER exited with status $CT_STATUS (an error diagnostic, a file that did not"
    echo "  compile, or a run that failed): read the end of the log before trusting the count"
  fi
else
  echo "clang-tidy: SKIPPED (run-clang-tidy / run-clang-tidy.py not found on PATH — ships with clang-tidy)"
fi
echo

# --- cppcheck ------------------------------------------------------------
if command -v cppcheck >/dev/null 2>&1; then
  echo "-- running cppcheck --"
  # An explicit --template gives one line per finding, with no source-code lines after it.
  cppcheck --enable=all --inconclusive --suppress=missingIncludeSystem --quiet \
           --template='{file}:{line}:{column}: {severity}: {message} [{id}]' \
           --project="$CDB" 2> "$OUT_DIR/cppcheck.log"
  CC_STATUS=$?
  CC_COUNT=$(grep -Ec ': (error|warning|style|performance|portability): .* \[[A-Za-z0-9_.-]+\]$' "$OUT_DIR/cppcheck.log" || true)
  echo "cppcheck: ${CC_COUNT:-0} findings (information messages not counted) -> $OUT_DIR/cppcheck.log"
  if [ "$CC_STATUS" -ne 0 ]; then
    # Without --error-exitcode cppcheck exits 0 even when it reports findings, so a non-zero
    # status here means the run itself failed (for example an unreadable project file).
    echo "  note: cppcheck exited with status $CC_STATUS: the run failed; read the log"
  fi
else
  echo "cppcheck: SKIPPED (not found on PATH)"
fi
echo

# --- include-what-you-use -------------------------------------------------
IWYU_TOOL=""
command -v iwyu_tool.py >/dev/null 2>&1 && IWYU_TOOL="iwyu_tool.py"
[ -z "$IWYU_TOOL" ] && command -v iwyu_tool >/dev/null 2>&1 && IWYU_TOOL="iwyu_tool"

if [ -n "$IWYU_TOOL" ]; then
  echo "-- running include-what-you-use --"
  "$IWYU_TOOL" -p "$BUILD_DIR" > "$OUT_DIR/iwyu.log" 2>&1
  IWYU_STATUS=$?
  # IWYU prints "<file> should add these lines:" and "<file> should remove these lines:"
  IWYU_COUNT=$(grep -Ec ' should (add|remove) these lines:$' "$OUT_DIR/iwyu.log" || true)
  echo "iwyu: ${IWYU_COUNT:-0} add/remove blocks -> $OUT_DIR/iwyu.log"
  if [ "$IWYU_STATUS" -ne 0 ]; then
    echo "  note: $IWYU_TOOL exited with status $IWYU_STATUS; check the log for files it could not"
    echo "  analyse before reading the count as complete"
  fi
else
  echo "iwyu: SKIPPED (iwyu_tool.py / iwyu_tool not found on PATH)"
fi
echo

echo "== Summary =="
echo "Logs are in $OUT_DIR. Triage before reading line by line:"
echo "  - group findings that share one root cause"
echo "  - drop checks that are pure style noise for this project"
echo "  - cross-reference remaining findings against code-smell-catalog.md"
echo "The counts come from each log's lines; they are not triaged findings."
echo "A clean run across all three tools means 'nothing obvious', not 'correct' —"
echo "the manual reading pass in the review contract still matters."
