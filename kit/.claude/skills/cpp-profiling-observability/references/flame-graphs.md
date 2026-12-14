# Flame graphs and profile viewers

How to turn stack samples into a picture, how to read it without fooling yourself, and which viewer
to use. Checked on 2026-11-27 against the FlameGraph repository and Brendan Gregg's pages, the
Hotspot, samply and Firefox Profiler documentation. Commands were not executed here.

## 1. What a flame graph is

A flame graph is a set of stack traces merged into one tree and drawn as stacked boxes.

- **Each box is a function** in a stack. The box below it is its caller.
- **The width of a box is the share of samples** in which that function was on the stack, at that
  position. Width is the only quantity in the picture.
- **The x-axis is not time.** Siblings are sorted alphabetically so that equal frames merge. Left to
  right means nothing. (`--flamechart` keeps time order and does not merge; that is a different
  picture.)
- **The colours mean nothing** by default (warm, randomised to tell boxes apart), except in
  differential graphs and in palettes that encode a type.
- **The top edge is where the CPU was.** A box with nothing above it across its width is a function
  executing its own code: self time. A wide box with a full row of children above it is only an
  ancestor.

Reading order:

1. Look along the top edge for wide plateaus: those are the functions burning CPU themselves.
2. For a plateau, read downwards to see who called it and whether one caller dominates.
3. Look for wide towers of the same shape in several places: the same callee reached from many
   callers. Its total is invisible in a flame graph; use the reversed view (`--reverse`) or a
   caller/callee table to add it up.
4. Search (Ctrl-F in the SVG) for what should not be there: `malloc`, `operator new`, `free`,
   `memcpy`, `__memmove`, `futex`, `pthread_mutex_lock`, `page_fault`, `clock_gettime`,
   `std::__detail` hash-table internals, exception unwinding (`_Unwind`, `__cxa_throw`). The search
   takes a regular expression and highlights every matching frame.

What it cannot tell you:

- anything about time not on the CPU (use an off-CPU graph, section 4);
- order or individual slow instances (a tail needs tracing);
- a function that was inlined, unless the unwinder had debug information: its time is in the
  caller's box;
- anything correct, if the stacks were broken: tall thin towers rooted at `[unknown]`, or many
  frames attached directly to the root, mean the unwinder failed
  (`references/linux-perf.md`, section 6). Fix that before reading further.

A sample count is a statistic. A box that is 0.5 % wide in a 30-second profile at 99 Hz is 15
samples; do not compare such boxes between two graphs.

## 2. Producing one from perf

The FlameGraph scripts (Brendan Gregg; Perl; used from a clone of the repository, which has a single
tagged release from 2017 and is still updated) work in three steps: capture, fold, render.

```bash
perf record -F 99 -g -p <pid> -- sleep 60          # or -a for the whole system (privileged)
perf script > out.perf
./stackcollapse-perf.pl out.perf > out.folded      # one line per unique stack: "a;b;c 123"
./flamegraph.pl out.folded > cpu.svg
```

The folded file is plain text, which is the point of the separate step:

```bash
grep 'Engine::on_order' out.folded | ./flamegraph.pl > on_order.svg     # only stacks through one function
grep -v 'epoll_wait' out.folded | ./flamegraph.pl > busy.svg            # drop idle waits
./stackcollapse-perf.pl --all out.perf | ./flamegraph.pl --color=java --hash > annotated.svg
```

`flamegraph.pl` options from its usage message: `--title`, `--subtitle`, `--width` (default 1200),
`--height` (frame height, default 16), `--minwidth` (omit narrower functions; pixels by default, or
a value with `%`), `--countname` (default "samples"), `--colors` (hot, mem, io, wakeup, chain,
java, js, perl, red, green, blue, aqua, yellow, purple, orange), `--hash` (colour keyed by function
name, so a function keeps its colour between graphs), `--cp` (consistent palette stored in
`palette.map`), `--reverse` (stack-reversed graph: merges by leaf), `--inverted` (icicle layout),
`--flamechart`, `--negate` (swap the differential hues).

Converters in the repository include `stackcollapse-perf.pl`, `stackcollapse.pl` (DTrace),
`stackcollapse-bpftrace.pl`, `stackcollapse-gdb.pl`, `stackcollapse-vtune.pl`,
`stackcollapse-instruments.pl`, `stackcollapse-vsprof.pl`, `stackcollapse-stap.pl` and
`stackcollapse-perf-sched.awk`. There is no converter for Callgrind output in that repository; view
Callgrind data in KCachegrind.

Sampling at 99 Hz for a minute is the README's example and a reasonable default for a first look. For
a short-lived phase raise the rate; for production keep it low and the duration long.

## 3. Differential flame graphs

To see what changed between two profiles:

```bash
./stackcollapse-perf.pl before.perf > before.folded
./stackcollapse-perf.pl after.perf  > after.folded
./difffolded.pl -n before.folded after.folded | ./flamegraph.pl > diff.svg
```

- The graph has the shape of the **second** profile; colour shows the change in each frame: red
  where it grew, blue where it shrank.
- `-n` normalises the first profile's total to the second's, so that a different number of samples
  is not read as a difference everywhere. `-x` strips hex addresses so frames match.
- Code that disappeared entirely is not in the second profile and so is not drawn. Generate the
  graph the other way round as well (`difffolded.pl after before | flamegraph.pl --negate`), which
  keeps the first profile's shape with the same colour meaning.
- Both profiles must come from the same workload, the same duration and the same sampling rate,
  with symbols that match (same build flags). Otherwise the picture shows the difference in
  set-up.

`perf diff` gives the same comparison as a table (`references/linux-perf.md`).

## 4. Off-CPU flame graphs

Here the width is **time blocked**, not samples: for each stack, the total time threads spent
switched out with that stack. It answers "what is this thread waiting for".

```bash
# bcc (root): folded output with a delimiter between kernel and user stacks, one process, 30 s
offcputime -df -p <pid> 30 > out.stacks
./flamegraph.pl --color=io --title="Off-CPU Time" --countname=us < out.stacks > offcpu.svg
```

`offcputime` and its options are in `references/ebpf-and-tracing.md`; `perf record --off-cpu` and
Hotspot's recording (next section) are alternatives. Reading it:

- The top frames are kernel functions (`schedule`, `futex_wait`, `io_schedule`,
  `do_epoll_wait`); the interesting part is the user frames below them: who blocked.
- A worker pool waiting for work is the widest tower and is not a problem. Filter the folded file
  (`grep -v`) or restrict the recording to the thread in question.
- Off-CPU time includes involuntary waits: a thread preempted while runnable appears with whatever
  stack it had. Stacks with no blocking call are preemption.
- The wake-up side (who released the lock, who wrote the data) is a separate analysis: bcc has
  `wakeuptime` and `offwaketime` for it (named by the off-CPU page; not examined here).
- User stacks need frame pointers: the BPF stack walker does not use DWARF.

On-CPU and off-CPU graphs are complements. For a latency problem produce both for the same thread
over the same interval, and compare their totals with the wall-clock time to see that nothing is
missing.

## 5. Viewers

| Tool | Input | What it adds | State on 2026-11-27 |
|---|---|---|---|
| FlameGraph `flamegraph.pl` | folded stacks | a self-contained SVG to attach to a ticket | repository active |
| `perf report` | `perf.data` | caller/callee tables, annotation; no extra install | part of perf |
| Hotspot (KDAB) | `perf.data` | GUI: flame graph, top-down and bottom-up trees, caller/callee, a per-thread timeline that filters every view by time range, CPU or thread, off-CPU view | v1.6.0 (2026-02-27), GPL; AppImage for any distribution |
| Firefox Profiler | text from `perf script -F +pid` | web UI: call tree, flame graph, stack chart over time, per-thread tracks; the profile stays local unless you choose to upload it | profiler.firefox.com |
| samply | records itself (`samply record ./app`) | records with perf events on Linux and opens the Firefox Profiler UI with symbols and source served locally; also macOS and Windows | v0.13.1; MIT or Apache-2.0 |
| speedscope | several formats (see its import documentation) | web UI with a time-ordered and a "left heavy" merged view | v1.25.0 |
| KCachegrind | Callgrind files | call graph with inclusive and exclusive cost, annotated source and assembly | KDE, released with KDE Gear |

Notes from the tools' own documentation:

- **Hotspot** recommends `perf record --call-graph dwarf` for its recordings. For wait-time analysis
  it documents this recording, which adds the scheduler tracepoint and switch events to the usual
  cycles event:

  ```bash
  perf record -e cycles -e sched:sched_switch --switch-events --sample-cpu -m 8M --aio -z \
      --call-graph dwarf ./app
  ```

  It then offers an "off-CPU time" cost next to cycles. The tracepoint needs the privileges
  described in `references/linux-perf.md`. Its README points out that this costs nothing when a
  lock is taken without entering the kernel: only real waits are recorded.
- **Firefox Profiler** from perf: `perf record -g -F 999 ./app`, then
  `perf script -F +pid > profile.perf`, then load the file at profiler.firefox.com. Its guide warns
  that perf samples only running threads, so the sample graph has gaps where a thread slept.
- **samply** samples at 1000 Hz by default. On Linux it records on-CPU samples only (its README
  says off-CPU samples are collected on macOS and Windows). It needs `perf_event_paranoid` at 1 or
  lower, or `CAP_PERFMON`; the README's suggestion to set the sysctl is a machine-wide change for
  the administrator. Build with `-g` for inlined frames and source view.
- A **time-ordered view** (Hotspot's timeline, the Firefox Profiler's stack chart, speedscope's
  time order) is what to use when the program has phases: select the phase, then read the merged
  graph for that range only. A flame graph over a whole run that includes start-up mostly shows
  start-up.

## 6. Flame graphs of other things

The folded format carries any count per stack, so the same picture works for:

- **allocations**: bytes or calls per stack (`heaptrack_print -F`, or stacks from a `malloc` probe);
- **page faults**: `perf record -e page-faults -g`: where memory is first touched;
- **cache misses or branch misses**: `perf record -e cache-misses:pp -g`;
- **system calls**: stacks from a tracepoint, to find who makes them;
- **lock wait**: off-CPU stacks filtered to `futex`.

Label the graph with what its width means (`--countname`, `--title`). A page-fault graph read as a
CPU graph leads to the wrong fix.

## 7. Checklist

- [ ] The binary is the optimised build with symbols, and the unwinding method matches how it was
      built.
- [ ] No large `[unknown]` or root-attached blocks.
- [ ] The title says what was measured: event, target, duration, rate, build.
- [ ] Idle threads are filtered or the graph is per thread.
- [ ] Conclusions are drawn from wide boxes only.
- [ ] A claim about change comes from a differential graph of comparable profiles, in both
      directions.
- [ ] A waiting problem was examined with an off-CPU graph, not a CPU graph.

## Sources

- FlameGraph repository, README and file list: https://github.com/brendangregg/FlameGraph
- CPU flame graphs: https://www.brendangregg.com/FlameGraphs/cpuflamegraphs.html
- Off-CPU flame graphs: https://www.brendangregg.com/FlameGraphs/offcpuflamegraphs.html
- Differential flame graphs: https://www.brendangregg.com/blog/2014-11-09/differential-flame-graphs.html
- Off-CPU analysis: https://www.brendangregg.com/offcpuanalysis.html
- Hotspot README: https://github.com/KDAB/hotspot
- samply README: https://github.com/mstange/samply
- Firefox Profiler, "Profiling with Linux perf": https://github.com/firefox-devtools/profiler/blob/main/docs-user/guide-perf-profiling.md
- speedscope README: https://github.com/jlfwong/speedscope
- KCachegrind: https://github.com/KDE/kcachegrind ; Valgrind manual, Callgrind chapter
