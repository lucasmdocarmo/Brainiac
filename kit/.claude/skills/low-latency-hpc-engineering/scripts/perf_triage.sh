#!/usr/bin/env bash
# perf_triage.sh — one command that collects the counters worth having and prints a verdict.
#
#   ./perf_triage.sh -- ./my_app --args           # run a command under perf
#   ./perf_triage.sh -p 12345 -d 10               # attach to a running pid for 10 s
#   ./perf_triage.sh -C 8-15 -d 10                # sample specific CPUs
#
# It degrades gracefully: counters unavailable on this PMU (or forbidden by
# perf_event_paranoid) are reported as missing rather than aborting the run.
#
# Linux only; needs bash, awk and perf. It installs nothing, changes no system setting and
# never runs sudo. Its one temporary file is created in the current directory and removed on
# exit. Attaching to a pid (-p) or to CPUs (-C) observes other processes: do it only where
# you are allowed to.
#
# Output parsing follows the "CSV FORMAT" section of perf-stat(1): counter value, unit, event
# name, run time, percentage of time the counter ran, then optional metric fields. The
# separator is ';' because the man page warns that commas inside fields are not quoted.
# Checked against the man page and perf's source with canned input; not run on a real PMU.
#
# Rationale for the counter set is in references/profiling-methodology.md.

set -uo pipefail

DURATION=""
PID=""
CPUS=""
OUT=""
trap '[ -n "$OUT" ] && rm -f "$OUT"' EXIT

usage() {
    sed -n '2,21p' "$0" | sed 's/^# \{0,1\}//'
    exit "${1:-0}"
}

need_value() {
    if [ $# -lt 2 ] || [ -z "$2" ]; then
        echo "error: $1 needs a value" >&2
        exit 2
    fi
}

while [ $# -gt 0 ]; do
    case "$1" in
        -d|--duration) need_value "$@"; DURATION="$2"; shift 2 ;;
        -p|--pid)      need_value "$@"; PID="$2";      shift 2 ;;
        -C|--cpus)     need_value "$@"; CPUS="$2";     shift 2 ;;
        -h|--help)     usage 0 ;;
        --)            shift; break ;;
        *)             break ;;
    esac
done

command -v perf >/dev/null 2>&1 || {
    echo "error: perf not found. It ships with the distribution's kernel tools package" >&2
    echo "  (linux-tools on Debian/Ubuntu, perf on RHEL/Fedora). This script installs nothing;" >&2
    echo "  ask whoever administers the machine." >&2
    exit 127
}

if [ -n "$DURATION" ] && [ -z "$PID" ] && [ -z "$CPUS" ]; then
    echo "error: -d SECONDS needs -p PID or -C CPUS (to time a command, pass it after --)" >&2
    exit 2
fi

PARANOID=$(cat /proc/sys/kernel/perf_event_paranoid 2>/dev/null || echo "unknown")
if [ "$PARANOID" != "unknown" ] && [ "$PARANOID" -gt 1 ] 2>/dev/null; then
    echo "note: kernel.perf_event_paranoid=$PARANOID: only user-space events of your own"
    echo "      processes are counted, and -C needs more privilege. Changing that sysctl is a"
    echo "      machine-wide decision for the machine's administrator; this script does not."
    echo
fi

OUT="$(mktemp ./perf_triage.XXXXXX)" || { echo "error: cannot create a temporary file here" >&2; exit 1; }

# Core set: portable across most PMUs. Vendor-specific events are attempted separately
# so that one unsupported event cannot invalidate the whole run.
EVENTS="task-clock,cycles,instructions,branches,branch-misses,cache-references,cache-misses"
EVENTS="$EVENTS,stalled-cycles-frontend,stalled-cycles-backend"
EVENTS="$EVENTS,page-faults,context-switches,cpu-migrations"
EVENTS="$EVENTS,L1-dcache-loads,L1-dcache-load-misses,LLC-loads,LLC-load-misses"
EVENTS="$EVENTS,dTLB-loads,dTLB-load-misses,iTLB-load-misses"

TARGET=()
if [ -n "$PID" ]; then
    TARGET=(-p "$PID")
elif [ -n "$CPUS" ]; then
    TARGET=(-C "$CPUS" -a)
fi
[ -n "$DURATION" ] && TARGET+=(-- sleep "$DURATION")

echo "=== collecting (this measures the whole run; make sure it is representative) ==="
if [ ${#TARGET[@]} -gt 0 ]; then
    LC_ALL=C perf stat -x ';' -e "$EVENTS" "${TARGET[@]}" 2>"$OUT"
else
    if [ $# -eq 0 ]; then
        echo "error: give a command after --, or use -p PID / -C CPUS with -d SECONDS" >&2
        usage 1
    fi
    LC_ALL=C perf stat -x ';' -e "$EVENTS" -- "$@" 2>"$OUT"
fi
STATUS=$?
[ $STATUS -ne 0 ] && echo "note: perf exited with status $STATUS; partial results may follow."

echo
echo "=== counters ==="
awk -F';' '
    # Lines whose first field is empty are the extra metric lines the man page describes
    # ("all earlier fields being empty"); lines starting with # are comments.
    $1 == "" || $1 ~ /^#/ { next }
    {
        val = $1; unit = $2; name = $3; shown = $3; mod = ""
        # Event modifiers (perf-list(1): u = user space, k = kernel, H = host, ...). perf adds
        # one itself when it must restrict an event: "cycles:u" when perf_event_paranoid forbids
        # kernel counting, ":H" where guest exclusion is required. On hybrid CPUs each core type
        # has its own PMU and line, "cpu_core/cycles/" and "cpu_atom/cycles/", and a modifier
        # then follows the last slash ("cpu_core/cycles/u"). Fold all forms to the bare name.
        if (name ~ /^[A-Za-z0-9_]+\/.*\/[A-Za-z]*$/) {
            mod = name; sub(/^.*\//, "", mod)
            sub(/^[A-Za-z0-9_]+\//, "", name); sub(/\/[A-Za-z]*$/, "", name)
        } else if (name ~ /:[A-Za-z]+$/) {
            mod = name; sub(/^.*:/, "", mod)
            sub(/:[A-Za-z]+$/, "", name)
        }
        if (mod ~ /u/ && mod !~ /k/) restricted = 1
        if (name == "") next
        if (val ~ /<not counted>|<not supported>/) { if (!(name in c)) missing[name] = 1; next }
        if (val !~ /^[0-9]+(\.[0-9]+)?$/) next
        c[name] += val + 0
        if (name == "task-clock" || name == "cpu-clock") clkunit[name] = unit
        delete missing[name]
        printf "  %-28s %18.0f\n", shown, val + 0
    }
    END {
        print ""
        print "=== derived ==="

        if (c["cycles"] > 0 && c["instructions"] > 0) {
            ipc = c["instructions"] / c["cycles"]
            printf "  IPC                          %18.3f\n", ipc
        }
        if (c["instructions"] > 0) {
            if ("branch-misses" in c && "branches" in c && c["branches"] > 0)
                printf "  branch miss rate             %17.3f%%\n", 100*c["branch-misses"]/c["branches"]
            if ("cache-misses" in c)
                printf "  cache misses / kilo-instr    %18.2f\n", 1000*c["cache-misses"]/c["instructions"]
            if ("L1-dcache-load-misses" in c)
                printf "  L1D MPKI                     %18.2f\n", 1000*c["L1-dcache-load-misses"]/c["instructions"]
            if ("LLC-load-misses" in c)
                printf "  LLC load MPKI                %18.2f\n", 1000*c["LLC-load-misses"]/c["instructions"]
            if ("dTLB-load-misses" in c)
                printf "  dTLB load MPKI               %18.2f\n", 1000*c["dTLB-load-misses"]/c["instructions"]
        }
        if ("L1-dcache-loads" in c && c["L1-dcache-loads"] > 0 && "L1-dcache-load-misses" in c)
            printf "  L1D hit rate                 %17.2f%%\n", 100*(1-c["L1-dcache-load-misses"]/c["L1-dcache-loads"])
        if ("LLC-loads" in c && c["LLC-loads"] > 0 && "LLC-load-misses" in c)
            printf "  LLC hit rate                 %17.2f%%\n", 100*(1-c["LLC-load-misses"]/c["LLC-loads"])
        # The clock events are reported in milliseconds (unit field "msec"); no frequency is
        # derived when the unit is anything else.
        clk = 0
        if ("task-clock" in c && clkunit["task-clock"] == "msec") clk = c["task-clock"]
        else if ("cpu-clock" in c && clkunit["cpu-clock"] == "msec") clk = c["cpu-clock"]
        if (clk > 0 && c["cycles"] > 0 && !restricted)
            printf "  achieved frequency (GHz)     %18.3f\n", c["cycles"]/(clk*1e6)
        if (restricted)
            print "  (events were restricted to user space: counts and rates exclude kernel work)"
        if ("stalled-cycles-frontend" in c && c["cycles"] > 0)
            printf "  frontend stalled cycles      %17.2f%%\n", 100*c["stalled-cycles-frontend"]/c["cycles"]
        if ("stalled-cycles-backend" in c && c["cycles"] > 0)
            printf "  backend stalled cycles       %17.2f%%\n", 100*c["stalled-cycles-backend"]/c["cycles"]

        print ""
        print "=== verdict (heuristic — confirm with toplev/VTune/uProf before acting) ==="
        verdicts = 0
        if (ipc > 0 && ipc < 0.8) {
            print "  * Low IPC (<0.8): the core is stalling, not computing."
            print "    Look at LLC MPKI and dTLB MPKI above; then run TMA (toplev -l2)."
            verdicts++
        }
        if ("LLC-load-misses" in c && c["instructions"] > 0 && 1000*c["LLC-load-misses"]/c["instructions"] > 10) {
            print "  * High LLC MPKI (>10): DRAM-bound. Distinguish LATENCY-bound (pointer chasing,"
            print "    too few misses in flight) from BANDWIDTH-bound (near STREAM ceiling) — the"
            print "    fixes are opposite. references/memory-and-cache.md section 10."
            verdicts++
        }
        if ("dTLB-load-misses" in c && c["instructions"] > 0 && 1000*c["dTLB-load-misses"]/c["instructions"] > 1) {
            print "  * High dTLB MPKI (>1): page-walk pressure. Try 2 MiB hugepages"
            print "    (madvise/hugetlbfs) or shrink the working set."
            verdicts++
        }
        if ("branch-misses" in c && "branches" in c && c["branches"] > 0 && 100*c["branch-misses"]/c["branches"] > 3) {
            print "  * Branch miss rate >3%: bad speculation. Sort/partition the data, use a"
            print "    branchless select, or specialize to devirtualize."
            verdicts++
        }
        if ("stalled-cycles-frontend" in c && c["cycles"] > 0 && 100*c["stalled-cycles-frontend"]/c["cycles"] > 25) {
            print "  * Frontend-bound (>25% of cycles): i-cache/decode pressure. PGO + BOLT for"
            print "    code layout, inline the hot path, move cold code out of line."
            verdicts++
        }
        if ("context-switches" in c && c["context-switches"] > 0)
            printf "  * %d context switches during the run. On an isolated latency-critical thread\n    this should be zero; each one also costs a cold cache. See os-and-kernel-tuning.md.\n", c["context-switches"]
        if ("page-faults" in c && c["page-faults"] > 1000)
            printf "  * %d page faults. Pre-fault (MAP_POPULATE), mlock, and preallocate if this is\n    a steady-state hot path.\n", c["page-faults"]
        if (verdicts == 0) {
            print "  No dominant stall signature in the portable counters. Next step: TMA level 2"
            print "  (toplev.py -l2, perf stat -M TopdownL2, VTune, or uProf) and a"
            print "  sampling profile to find where the time goes."
        }

        n = 0
        for (m in missing) n++
        if (n > 0) {
            print ""
            printf "  (%d events unavailable on this PMU/permission level:", n
            for (m in missing) printf " %s", m
            print ")"
        }
    }
' "$OUT"

echo
echo "=== next steps ==="
echo "  sampling profile : perf record -F 999 -g -- <cmd> && perf report --stdio"
echo "  microarch (TMA)  : toplev.py -l2 <cmd>   |   perf stat -M TopdownL2 -- <cmd>"
echo "  false sharing    : perf c2c record -a -- sleep 5 && perf c2c report --stdio"
echo "  off-CPU time     : offcputime -df -p <pid> 30 | flamegraph.pl > offcpu.svg  (offcputime-bpfcc on Debian/Ubuntu)"
echo "  memory access    : perf mem record <cmd> && perf mem report --stdio"
