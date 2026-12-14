#!/usr/bin/env bash
# perf-triage.sh - run the standard hardware-counter set against a workload and
# classify the bottleneck before anyone proposes a fix.
#
# The point is discipline, not automation: a hypothesis is cheap, a counter is
# evidence. This prints the counters, the derived ratios, a classification, and
# the reference file to read next.
#
# Usage:
#   ./perf-triage.sh ./my_binary [args...]
#   ./perf-triage.sh -p 12345              # attach to a running pid for 5 s
#   REPS=5 ./perf-triage.sh ./my_binary    # average over 5 repetitions
#
# Requires: Linux perf. This script changes no system setting, uses no sudo and
# runs no git command. It writes the raw counter file to ./.perf-triage/ (or
# $OUTDIR) and deletes nothing. If kernel.perf_event_paranoid blocks the
# counters, changing it is a machine setting for an administrator to decide.
#
# The thresholds below are rules of thumb for a first classification, not
# limits from a specification: confirm with the tool the verdict names.
set -uo pipefail

REPS="${REPS:-3}"
DUR="${DUR:-5}"
OUTDIR="${OUTDIR:-./.perf-triage}"

die() { printf 'perf-triage: %s\n' "$*" >&2; exit 1; }

command -v perf >/dev/null 2>&1 || die "perf not found (install linux-tools for your kernel)"
[ $# -ge 1 ] || die "usage: $0 <binary> [args...]  |  $0 -p <pid>"

PARANOID=$(cat /proc/sys/kernel/perf_event_paranoid 2>/dev/null || echo 2)
if [ "$PARANOID" -gt 2 ]; then
  die "kernel.perf_event_paranoid=$PARANOID blocks counters for unprivileged users; ask the machine's administrator"
fi

# Counter set chosen to separate the four classic bottleneck classes:
#   retire rate (IPC), memory locality, branch prediction, and pipeline stalls.
EVENTS="task-clock,cycles,instructions,branches,branch-misses,cache-references,cache-misses,stalled-cycles-frontend,stalled-cycles-backend,page-faults,context-switches"

mkdir -p "$OUTDIR" || die "cannot create $OUTDIR"
TMP="$OUTDIR/perf-stat.$$.csv"   # kept as the record of this run; nothing is deleted

echo "=== perf stat (${REPS} repetitions) ==="
if [ "${1:-}" = "-p" ]; then
  [ $# -ge 2 ] || die "-p needs a pid"
  perf stat -e "$EVENTS" -r "$REPS" -x, -o "$TMP" -p "$2" -- sleep "$DUR" 2>/dev/null
else
  perf stat -e "$EVENTS" -r "$REPS" -x, -o "$TMP" -- "$@" 2>/dev/null
fi
[ -s "$TMP" ] || die "perf produced no output (permissions, or the workload exited immediately)"

# perf -x, emits: value,unit,event,run_time,pct,...   Comment lines start with #.
# Without privileges perf counts user space only and names the event "cycles:u";
# hybrid CPUs prefix the PMU ("cpu_core/cycles/", possibly with a modifier after
# the last slash). Strip the prefix and any modifier before comparing.
val() {
  awk -F, -v e="$1" '{
    n = $3; sub(/:[a-zA-Z]+$/, "", n); sub(/^[a-z_]+\//, "", n); sub(/\/[a-zA-Z]*$/, "", n)
    if (n == e && $1 ~ /^[0-9.]+$/) { print $1; exit }
  }' "$TMP"
}

CYCLES=$(val cycles);            INSNS=$(val instructions)
BR=$(val branches);              BRM=$(val branch-misses)
CREF=$(val cache-references);    CMISS=$(val cache-misses)
FE=$(val stalled-cycles-frontend); BE=$(val stalled-cycles-backend)
PF=$(val page-faults);           CS=$(val context-switches)

awk -F, '$1 ~ /^[0-9.]+$/ {printf "  %-28s %s\n", $3, $1}' "$TMP"
echo "  (raw output kept in $TMP)"

echo
echo "=== derived ratios ==="
ratio() { # ratio <num> <den> -> percentage or n/a
  if [ -n "${1:-}" ] && [ -n "${2:-}" ] && [ "${2:-0}" != "0" ]; then
    awk -v a="$1" -v b="$2" 'BEGIN{printf "%.2f", (a/b)*100}'
  else echo "n/a"; fi
}
IPC="n/a"
if [ -n "${CYCLES:-}" ] && [ -n "${INSNS:-}" ] && [ "${CYCLES:-0}" != "0" ]; then
  IPC=$(awk -v i="$INSNS" -v c="$CYCLES" 'BEGIN{printf "%.2f", i/c}')
fi
BRMR=$(ratio "${BRM:-}" "${BR:-}")
CMR=$(ratio "${CMISS:-}" "${CREF:-}")
FER=$(ratio "${FE:-}" "${CYCLES:-}")
BER=$(ratio "${BE:-}" "${CYCLES:-}")

printf "  IPC (instructions/cycle)      %s   (>2.0 healthy, <1.0 stalled)\n" "$IPC"
printf "  branch miss rate              %s%%  (>5%% = mispredict-bound)\n" "$BRMR"
printf "  LLC miss rate                 %s%%  (>20%% = memory-bound)\n" "$CMR"
printf "  frontend-stalled cycles       %s%%  (>25%% = I-cache/decode bound)\n" "$FER"
printf "  backend-stalled cycles        %s%%  (>40%% = memory/execution bound)\n" "$BER"
printf "  page faults / ctx switches    %s / %s\n" "${PF:-n/a}" "${CS:-n/a}"

echo
echo "=== classification and next step ==="
gt() { awk -v a="${1:-0}" -v b="$2" 'BEGIN{exit !(a+0 > b)}' 2>/dev/null; }

VERDICT=0
if [ "$CMR" != "n/a" ] && gt "$CMR" 20; then
  echo "  MEMORY-BOUND: LLC miss rate ${CMR}%. Layout, not instructions, is the lever."
  echo "    -> perf c2c record/report to separate false sharing from capacity misses"
  echo "    -> read references/memory-and-ownership.md (layout, SoA/AoS, false sharing)"
  echo "    -> read references/hardware-substrate.md (cache hierarchy, prefetcher)"
  VERDICT=1
fi
if [ "$BRMR" != "n/a" ] && gt "$BRMR" 5; then
  echo "  BRANCH-BOUND: ${BRMR}% mispredict (each costs on the order of 15-20 cycles)."
  echo "    -> sort/partition input, branchless select, [[likely]]/[[unlikely]], PGO"
  echo "    -> read references/hardware-substrate.md (pipeline, predictor)"
  VERDICT=1
fi
if [ "$FER" != "n/a" ] && gt "$FER" 25; then
  echo "  FRONTEND-BOUND: ${FER}% frontend stalls - I-cache misses or decode limits."
  echo "    -> split cold paths ([[gnu::cold]]), reduce inlining of cold code, BOLT/PGO layout"
  echo "    -> read references/compiler-internals.md (inlining, layout)"
  VERDICT=1
fi
if [ "$BER" != "n/a" ] && gt "$BER" 40; then
  echo "  BACKEND-BOUND: ${BER}% backend stalls - waiting on memory or execution ports."
  echo "    -> confirm with perf mem record; check dependency chains and SIMD opportunity"
  echo "    -> read references/latency-and-queueing.md (roofline: compute vs bandwidth)"
  VERDICT=1
fi
if [ -n "${CS:-}" ] && gt "${CS:-0}" 1000; then
  echo "  SCHEDULING NOISE: ${CS} context switches - jitter source, not throughput."
  echo "    -> pin threads, check oversubscription, CPU isolation for real-time paths"
  echo "    -> read references/latency-and-queueing.md (jitter taxonomy)"
  VERDICT=1
fi
if [ "$VERDICT" -eq 0 ]; then
  echo "  No single counter class dominates. That usually means the cost is elsewhere:"
  echo "    -> queueing (utilization), syscalls, or lock contention, none of which show here"
  echo "    -> perf trace -s -e futex and perf record --off-cpu for user-space lock waits"
  echo "       (perf lock sees only kernel locks), perf sched for run-queue delay,"
  echo "       and read references/latency-and-queueing.md"
fi

echo
echo "  Reminder: change one thing, re-measure, keep or revert. Never batch fixes."
