---
description: "Scan-only audit of a named C++ hot path against .claude/rules/cpp/hot-path.md and the hot-path checklist of the code-reviewer-cpp skill: allocations, system calls and page faults, locks and blocking, shared_ptr copies, memory orderings and ABA, false sharing, dispatch and branches, data layout, NUMA placement, and how the tail is measured. Each finding gives the construct with file:line, why it costs, the tool and exact command that would prove it, and the fix. Changes nothing and runs no measurement: the commands are for the user. Use before optimizing, or to review a latency-critical path as it stands."
argument-hint: "<entry point: function, handler, file or directory> [--budget <target>]"
---

Arguments: $ARGUMENTS

Audit a hot path as it stands and report. This command changes nothing: no edits, no builds, no
profilers, no benchmarks. It reads code and build configuration and writes the commands that would
prove each suspicion. Git: none.

## 1. Name the path and why it is hot

- The entry point comes from the arguments: a function, a message handler, a file or a directory.
  None given: ask.
- Hot means a stated latency or throughput requirement, a benchmark, a marker in the repo, or a
  profile (`.claude/rules/cpp/hot-path.md`). If nothing says so, ask once for the evidence and the budget
  (`--budget`, for example "p99.9 under 20 µs at 200k messages per second"). Without a budget the
  audit still runs; the report says that no finding can be ranked against a target.
- Note what decides the cost of a construct: the standard, the compilers and standard libraries
  (small-buffer sizes differ per library), the optimisation level, `-fno-exceptions`, `-fno-rtti`,
  LTO (it decides whether a virtual call can be devirtualised across files). Read them from the
  presets or `compile_commands.json`.

## 2. Map the path

From the entry point, follow the calls with Grep and Read through decode, logic, state updates and
publication, and stop where work leaves the hot thread (a queue hand-off, a different thread).
Write the path down as a short list with file:line, the thread that runs each step, and what is
shared with other threads. Start-up code is out of scope except for what it must prepare:
reserved capacity, pools, pre-faulted and locked memory, thread placement.

## 3. Check every step

Load `.claude/skills/code-reviewer-cpp/references/hot-path-review.md`. Apply its "Reading the diff"
table to the whole path rather than to a diff, then parts A to C:

| Area | Look for | Detail |
|---|---|---|
| A. Allocation | `std::string` built or concatenated past its small-string buffer, `std::to_string`, `std::format`, streams; `push_back` without `reserve`; `std::function` with captures; `make_shared` and `shared_ptr` copies; node-based containers; `new`; `throw` on an expected outcome; coroutine frames | part A; `.claude/skills/cpp-memory-allocators/references/allocation-cost-and-detection.md` |
| B. Contention and concurrency | a mutex, condition variable or blocking wait; a `memory_order` with no comment; a release/acquire pair missing on publication; compare-exchange on a pointer or index without an ABA argument; adjacent fields written by different threads; an atomic that is not `is_always_lock_free` | part B; `.claude/skills/cpp-lock-free-concurrency/SKILL.md` sections 2 and 6 |
| C1. Tail | how the path is measured today: percentiles, maximum, sample count, open or closed loop | part C1 |
| C2. Cache and memory | pointer chasing, hot and cold fields mixed, a field added to a struct iterated in bulk, array of structures where one field is read | part C2 |
| C3. System calls and faults | logging that writes, `std::endl`, file or socket I/O, `sleep`, `yield`, a large buffer first touched on the path | part C3 |
| C4. Branches and dispatch | `virtual`, a `std::function` call or a function pointer in an inner loop with targets known at compile time; unpredictable data-dependent branches | part C4 |
| C5. NUMA and placement | threads not pinned, memory first touched by another thread than the one that uses it | part C5 |

Also, where the path has them:

- network I/O: the checklist in `.claude/skills/cpp-low-latency-networking/references/measuring-and-review.md` section 4;
- broker, database or cache clients: `.claude/skills/cpp-data-messaging/references/hot-path-hand-off.md`;
- logging, metrics and tracing: "Telemetry on a hot path" in `.claude/skills/cpp-profiling-observability/SKILL.md`;
- security checks (bounds, hardened library, validation): never propose removing one; the cost and
  the alternatives are in `.claude/skills/cpp-security-hardening/SKILL.md` section 4.

## 4. Write each finding

- **Construct:** what it is, at file:line.
- **Why it costs:** which of the costs in `.claude/rules/cpp/hot-path.md` it is (allocation, system call,
  page fault, lock or futex wait, cache or TLB miss, branch misprediction, indirect call, false
  sharing, copy) and the mechanism, as the reference states it. A number appears only with its source
  from the skill; otherwise none.
- **Prove it:** the tool, the exact command and what its output would show. Use the commands the
  skills give, for example:
  - allocations: a counting `operator new` test around the path, expecting 0
    (`allocation-cost-and-detection.md` section 3); `heaptrack ./bench`, then `heaptrack_print <file>`;
  - system calls: `perf trace -s -p <pid> -- sleep 10`, or `strace -f -c ./bench`;
  - page faults and switches: `perf stat -e page-faults,context-switches,cpu-migrations -p <pid> -- sleep 10`;
  - cache and branches: `perf stat -e cycles,instructions,cache-misses,branch-misses -- ./bench`, `perf stat -d -- ./bench`;
  - false sharing: `perf c2c record --all-user -- -g ./app args`, then `perf c2c report --stdio`;
  - data races: the ThreadSanitizer build of `.claude/commands/cpp-validate.md` step 5;
  - NUMA: `numastat -p <pid>`.
- **Fix:** the change, in the repo's standard, and what it costs in clarity, safety or portability.
- **Priority:** the table in `hot-path-review.md` ("Severity for hot-path findings"): a data race, a
  wrong ordering, ABA or a reachable deadlock is P0 without any measurement; an unmeasured
  allocation, system call, lock or log on the path is P1, written as a hypothesis; an unmeasured
  layout, dispatch or branch concern is P2.

`perf` needs access to the performance counters, and some commands need privileges or attach to a
process: the user runs them, on the target machine, against a release build with symbols. Never
lower `perf_event_paranoid` or any other machine setting.

## 5. Report

```markdown
## Hot-path audit: <entry point> (C++<NN>, <compiler and library>, budget: <target or none>)
Why it is hot: <the evidence>

### The path
1. `file.cpp:40` decode (thread: feed) ...

| # | P | Construct | Location | Cost | Prove with |
|---|---|---|---|---|---|

### 1. [P1] <title>
`file.cpp:88` · allocation
**Why it costs:** ...
**Prove it:** `<command>`; expect ...
**Fix:** ...
**Trade-off:** ...

### Measurement plan
<the few commands, in order, that rank these findings on the target: what each shows and which findings it settles>

### Not examined
<code outside the path, code that could not be read, build settings that could not be determined>
```

Offer next steps: `/cpp-benchmark` when the path has no benchmark, `/cpp-optimize` with a target
to change it. Add no line to `.claude/progress.log`.
