#!/usr/bin/env bash
# sanitizer-matrix.sh - build and run one target under each sanitizer configuration
# that can legally be combined, and report which passed.
#
# Run this before claiming memory or concurrency correctness. ASan and TSan are
# mutually exclusive, so they need separate builds; that is the whole reason this
# script exists rather than one flag.
#
# Usage:
#   ./sanitizer-matrix.sh src.cpp [more.cpp ...] [-Iinclude -lfoo ...] [-- run-args...]
#   CXX=clang++ STD=c++23 ./sanitizer-matrix.sh src.cpp -Iinclude
#   MSAN=1 ./sanitizer-matrix.sh src.cpp     # only meaningful if every dependency
#                                            # (including libc++) is MSan-instrumented
#
# Anything before `--` that starts with `-` is passed to the compiler (include
# paths, defines, libraries); everything else is a source file. Anything after
# `--` is passed to the binary at run time.
#
# GCC or Clang on Linux or macOS. Builds go to ./.sanitizer-matrix (or $OUTDIR);
# the script deletes nothing, uses no sudo, and runs no git command.
set -uo pipefail

CXX="${CXX:-g++}"
STD="${STD:-c++20}"
OUTDIR="${OUTDIR:-./.sanitizer-matrix}"
MSAN="${MSAN:-0}"

SRCS=()
EXTRA=()
ARGS=()
seen_sep=0
for a in "$@"; do
  if [ "$a" = "--" ]; then seen_sep=1; continue; fi
  if [ "$seen_sep" -eq 1 ]; then ARGS+=("$a")
  elif [ "${a#-}" != "$a" ]; then EXTRA+=("$a")
  else SRCS+=("$a"); fi
done
[ "${#SRCS[@]}" -ge 1 ] || { echo "usage: $0 <src.cpp...> [compiler-flags] [-- run-args...]" >&2; exit 1; }

command -v "$CXX" >/dev/null 2>&1 || { echo "compiler '$CXX' not found" >&2; exit 1; }
mkdir -p "$OUTDIR"

# -O1 keeps the sanitizers' reports readable while still exercising the optimizer;
# -fno-omit-frame-pointer is what makes the stack traces usable at all.
COMMON="-std=$STD -g -O1 -fno-omit-frame-pointer -Wall -Wextra -pthread"

PASS=0; FAIL=0
declare -a SUMMARY

run_cfg() {
  local name="$1"; shift
  local flags="$1"; shift
  local env_prefix="$1"; shift
  local bin="$OUTDIR/$name"

  printf '\n=== %s ===\n' "$name"
  # shellcheck disable=SC2086
  if ! $CXX $COMMON $flags -o "$bin" "${SRCS[@]}" "${EXTRA[@]+"${EXTRA[@]}"}" 2>"$OUTDIR/$name.build.log"; then
    echo "BUILD FAILED - see $OUTDIR/$name.build.log"
    tail -20 "$OUTDIR/$name.build.log"
    SUMMARY+=("$name: BUILD FAILED"); FAIL=$((FAIL+1)); return
  fi
  echo "built: $bin"
  if env $env_prefix "$bin" "${ARGS[@]+"${ARGS[@]}"}" >"$OUTDIR/$name.run.log" 2>&1; then
    echo "clean run"
    SUMMARY+=("$name: PASS"); PASS=$((PASS+1))
  else
    echo "FAILED (exit $?) - report follows:"
    tail -40 "$OUTDIR/$name.run.log"
    SUMMARY+=("$name: FAIL - see $OUTDIR/$name.run.log"); FAIL=$((FAIL+1))
  fi
}

# ASan + UBSan together: memory errors and undefined behaviour in one build.
# halt_on_error=1 makes the first finding the exit code, so CI cannot ignore it.
run_cfg "asan-ubsan" \
  "-fsanitize=address,undefined -fno-sanitize-recover=all" \
  "ASAN_OPTIONS=detect_leaks=1:halt_on_error=1:abort_on_error=0 UBSAN_OPTIONS=print_stacktrace=1:halt_on_error=1"

# TSan: separate build, mutually exclusive with ASan. Data races are UB, so a
# clean ASan run says nothing about them.
run_cfg "tsan" \
  "-fsanitize=thread" \
  "TSAN_OPTIONS=halt_on_error=1:second_deadlock_stack=1"

# MSan: uninitialised reads. Only trustworthy when every linked library is also
# MSan-instrumented, which is why it is opt-in.
if [ "$MSAN" = "1" ] && ! "$CXX" --version 2>/dev/null | grep -qi clang; then
  echo
  echo "=== msan (skipped) ==="
  echo "MemorySanitizer exists only in Clang; set CXX=clang++"
elif [ "$MSAN" = "1" ]; then
  run_cfg "msan" \
    "-fsanitize=memory -fsanitize-memory-track-origins=2" \
    "MSAN_OPTIONS=halt_on_error=1"
else
  echo
  echo "=== msan (skipped) ==="
  echo "set MSAN=1 to enable; requires an MSan-instrumented libc++ or the reports are noise"
fi

echo
echo "=== summary ==="
for line in "${SUMMARY[@]}"; do echo "  $line"; done
printf '  %d passed, %d failed\n' "$PASS" "$FAIL"
echo
echo "  Typical slowdown (Clang docs): ASan ~2x, MSan ~3x, TSan 5x-15x. Use reduced workloads."
echo "  A clean matrix is evidence of absence only for the paths the run actually executed."
echo "  Stress concurrent targets with thread counts above core count before believing TSan."
[ "$FAIL" -eq 0 ]
