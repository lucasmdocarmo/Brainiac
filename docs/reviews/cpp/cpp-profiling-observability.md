# Log: cpp-profiling-observability (new skill)

Written 2026-11-27. Files: `kit/.claude/skills/cpp-profiling-observability/SKILL.md`, `NOTICE.md` and
eight files under `references/`. This log records the sources fetched per file, what was compiled and
where, what could not be compiled or executed, errors found in the inputs, and what is left open.

## 1. How it was checked

- Pages and files were fetched with `curl` and read as text: the perf manual sources and other files
  of the Linux kernel tree (raw.githubusercontent.com/torvalds/linux), docs.kernel.org, man7.org,
  valgrind.org, lttng.org, grafana.com, prometheus.io, opentelemetry.io, brendangregg.com, and raw
  files of each tool's repository at a named tag where one exists. Seventeen further questions (vendor
  pages, method pages, bibliographic records, back-end descriptions) were answered by a fetch-only
  helper from the pages named in section 2; its "not confirmed" answers were either resolved by a
  second fetch or left out of the skill.
- Versions and dates come from each repository's release feed (`releases.atom`) and commit feed on
  2026-11-27. The GitHub REST API was not used.
- Examples were compiled and run through the Compiler Explorer API:

  | Name | Compiler | Flags |
  |---|---|---|
  | gcc | GCC 16.2 | `-std=c++20 -O2 -Wall -Wextra -Wpedantic -Werror -pthread` (`-O1` for the Quill and nanobench examples: `-O2` exceeded the service's build time limit) |
  | clang | Clang 23.1 | the same, `-O2` |
  | msvc | MSVC 19.51 | `/std:c++20 /W4 /WX /permissive- /EHsc`, compile only on 2026-11-27; the four portable programs were also executed on 2026-11-30 (final revision) |
  | asan | GCC 16.2 and Clang 23.1 | `-O1 -g -fsanitize=address,undefined -fno-sanitize-recover=all` |
  | tsan | GCC 16.2 and Clang 23.1 | `-O1 -g -fsanitize=thread` |

- Two libraries that are not in Compiler Explorer's list were built from source through its CMake
  mode, with the library sources sent as additional files: HdrHistogram_c 0.12.1 (`src/hdr_histogram.c`
  and its headers) and the Tracy 0.15 client (`public/TracyClient.cpp` and the 76 files it includes,
  tag v0.15.0, with `TRACY_ENABLE`).
- After all files were written, every `cpp` block was extracted again from the published markdown and
  recompiled with the recipe above (18 blocks: 14 compiled and run, 4 marked as not compilable there).
  The published code is therefore the code that was compiled.
- **No profiler, tracer or load generator was executed.** Compiler Explorer has no perf, no eBPF, no
  PMU access and no Valgrind. Every command line and option was checked against the tool's manual page,
  documentation or source and the skill states this in each file.

## 2. Sources per file

| File | Sources fetched |
|---|---|
| `references/linux-perf.md` | `tools/perf/Documentation/` perf-stat, perf-record, perf-report, perf-annotate, perf-script, perf-diff, perf-top, perf-list, perf-probe, perf-buildid-cache, perf-archive, perf-mem, perf-c2c, perf-lock, perf-sched, perf-trace, perf-inject, perf-amd-ibs, topdown.txt, jit-interface.txt, jitdump-specification.txt; `tools/perf/builtin-record.c` and `builtin-top.c` (default frequency 4000); `tools/perf/util/stat-display.c`; `kernel/events/core.c`; `Documentation/admin-guide/sysctl/kernel.rst`; `Documentation/admin-guide/perf-security.rst`; perf_event_open(2); pmu-tools README; SystemTap wiki UserSpaceProbeImplementation |
| `references/method-and-benchmarking.md` | brendangregg.com usemethod and offcpuanalysis; Grafana's RED method article; Semantic Scholar records for the Yasin (ISPASS 2014) and Mytkowicz et al. (ASPLOS 2009) papers; perf-stat and topdown.txt; docs.kernel.org cpufreq, intel_pstate, l1tf (SMT control); Google Benchmark `docs/user_guide.md`, `reducing_variance.md`, `tools.md`, `perf_counters.md`, `random_interleaving.md`; nanobench README; Valgrind Cachegrind chapter |
| `references/flame-graphs.md` | FlameGraph README and repository file list; brendangregg.com cpuflamegraphs, offcpuflamegraphs, differential flame graphs; Hotspot README; samply README; Firefox Profiler `guide-perf-profiling.md`; speedscope README |
| `references/ebpf-and-tracing.md` | bpftrace `docs/language.md`, `docs/stdlib.md`, `docs/tutorial_one_liners.md`, `man/adoc/bpftrace.adoc`, CHANGELOG; bcc man pages runqlat, offcputime, funclatency, biolatency, tcpretrans, profile, and README; capabilities(7); sysctl `unprivileged_bpf_disabled`; lttng.org documentation v2.15 and home page; dtrace.org; oracle/dtrace-utils README; strace manual source and man7 page; ltrace(1) |
| `references/profilers-and-instrumentation.md` | Intel VTune product page, download page and user guide (analysis types); perf-amd-ibs; Valgrind manual core, Cachegrind, Callgrind, Massif, DHAT chapters and home page; heaptrack README and `heaptrack_print.cpp`; gperftools `docs/cpuprofile.adoc`, README, COPYING; Tracy v0.15.0 `Tracy.hpp`, `TracyProfiler.cpp`, README, NEWS, LICENSE; Perfetto README, `tracing-sdk.md`, `track-events.md`, SDK v59.1 `perfetto.h`; perf_event_open(2); libpfm4 README; PAPI `papi.h` and RELEASENOTES |
| `references/latency-measurement.md` | HdrHistogram site; HdrHistogram_c 0.12.1 header, source, README, LICENSE; wrk2 README and `src/wrk.c`; k6 docs (open and closed models, constant-arrival-rate, thresholds, metrics reference, test types, soak testing) and the k6-docs repository; clock_gettime(2), vdso(7), time_namespaces(7); `kernel/time/clocksource.c`; `arch/x86/kernel/cpu/intel.c`; kernel-parameters (`clocksource=`, `tsc=`); Intel SDM RDTSC and RDTSCP text through felixcloutier.com; eel.is [time.clock] |
| `references/logging-and-telemetry.md` | Quill v13.1.0 README, CHANGELOG, `FrontendOptions.h`, `BackendOptions.h`, LICENSE; spdlog v1.17.0 README, `logger.h`, `async.h`, `async_logger.h`, `thread_pool.h`, `mpmc_blocking_q.h`, `log_msg_buffer.h`, `version.h`; NanoLog README and commit feed; fmt LICENSE and release feed; prometheus-cpp v1.3.0 README, `counter.cc`, `gauge.cc`, `histogram.cc`, `family.cc`; Prometheus metric types, histograms, native histograms specification; StatsD `docs/metric_types.md`; DogStatsD datagram page; opentelemetry-cpp v1.30.0 README, CHANGELOG, `batch_span_processor.cc`, options and factory headers, `tracer.h`, `tracer_provider.h`, `span.h`, `resource.h`, `provider.h`, `examples/otlp/grpc_main.cc`; OpenTelemetry trace SDK specification, SDK environment variables, C++ language page; Loki and Tempo documentation front pages; elastic.co/elastic-stack; Dynatrace metric ingestion page |
| `references/investigation-playbook.md` | no new sources: built from the files above |

## 3. What was compiled

Fourteen complete programs, each on GCC 16.2 and Clang 23.1 without warnings, and run with exit code 0.

| Example (file) | Extra | Result worth recording |
|---|---|---|
| latency recorder with coordinated-omission simulation (latency-measurement) | MSVC compile (executed on 2026-11-30, same output); ASan+UBSan on both | deterministic output, identical on both compilers; it is the table in that file |
| HdrHistogram_c use (latency-measurement) | built with the library's own source, CMake mode | 270 440 bytes per histogram; raw p99 100 031 ns, corrected 400 031 743 ns |
| clock costs and TSC calibration (latency-measurement) | Linux x86-64 only | two hosts: `clock_gettime` about 27 ns on one and about 600 ns on the other (system call path) |
| Google Benchmark example (method-and-benchmarking) | library "trunk" on Compiler Explorer, built as DEBUG | figures not quoted as measurements |
| nanobench example (method-and-benchmarking) | nanobench 4.6.0; GCC at `-O1` | `perf_event_open` refused in the sandbox; the library reports it and continues |
| bootstrap comparison (method-and-benchmarking) | MSVC compile (executed on 2026-11-30, same intervals) | same intervals on GCC and Clang with the fixed seed |
| Tracy instrumentation (profilers-and-instrumentation) | Tracy 0.15 client from source, `TRACY_ENABLE`; also with `TRACY_ON_DEMAND` on GCC | runs with no viewer attached |
| `perf_event_open` group counter (profilers-and-instrumentation) | Linux only | the sandbox returns EACCES; the program's fallback path ran, the counting path did not |
| Quill 13.1.0 (logging-and-telemetry) | GCC at `-O1` | custom `FrontendOptions`, `FrontendImpl`, `preallocate()` compile as written |
| spdlog async (logging-and-telemetry) | spdlog 1.15.2 (newest on the service; current is 1.17.0) | |
| {fmt} `format_to_n` with `FMT_COMPILE` (logging-and-telemetry) | fmt 12.0.0 | |
| binary logger with SPSC ring (logging-and-telemetry) | MSVC compile (executed on 2026-11-30); ASan+UBSan and TSan on both | no sanitizer findings |
| per-thread atomic metrics, Prometheus text (logging-and-telemetry) | MSVC compile (executed on 2026-11-30); ASan+UBSan and TSan on both | no sanitizer findings |
| StatsD UDP client (logging-and-telemetry) | Linux only | sends return without blocking with no listener |

MSVC needs `#pragma warning(disable : 4324)` for the two examples with `alignas(64)` members, as in the
kit's other skills; the pragma is in the published code.

## 4. What was not compiled or not executed

| Item | Why | What was done instead |
|---|---|---|
| Perfetto SDK example | the amalgamated SDK is 11.8 MB; the service rejects the request (HTTP 413) | every identifier checked against `perfetto.h` of v59.1 and the SDK documentation; marked "not compiled" |
| OpenTelemetry C++ fragment | library not available on the service | every call checked against headers and the OTLP gRPC example at v1.30.0; marked |
| prometheus-cpp fragment | library not available | calls as in the README of v1.3.0; marked |
| USDT fragment (`<sys/sdt.h>`) | header not installed on the service | macro name from the SystemTap documentation; marked |
| k6 script | JavaScript, no k6 available | option names checked against the k6 documentation; marked |
| the counting path of the `perf_event_open` example | sandbox denies the system call | compiled; stated next to the example |
| every `perf`, `toplev`, bcc, `bpftrace`, `lttng`, `strace`, `valgrind`, `heaptrack`, `wrk`, FlameGraph command | no such tools on the service | options checked against manuals or source; each file says so |

## 5. Errors found in the inputs

### Skill pack (`low-level-dev-skills`)

| Where | Statement | What the primary source says |
|---|---|---|
| `profilers/linux-perf` | `perf_event_paranoid`: "2 = only CPU stats (not kernel), 1 = user+kernel, 0 = all" | kernel sysctl documentation: -1 allows almost everything; >= 0 disallows raw and ftrace tracepoints; >= 1 disallows CPU event access; >= 2 disallows kernel profiling, all for users without `CAP_PERFMON` |
| `profilers/linux-perf` | `perf record` "default: sample at 1000 Hz" | `builtin-record.c`: default frequency 4000 |
| `profilers/linux-perf/references/events.md` | `cache-references` and `cache-misses` described as L1D accesses and misses | generic events mapped per CPU model by the kernel; the L1 data cache events are the separate `L1-dcache-*` names |
| `profilers/linux-perf`, `events.md` | `stalled-cycles-frontend/backend` presented as generally available with 20 % thresholds; fixed "good/bad" IPC and miss-rate thresholds | not implemented on many current x86 CPUs; no primary source for the thresholds; the skill uses top-down metrics and comparisons instead |
| `profilers/flamegraphs` | `stackcollapse-callgrind.pl` | no such script in the FlameGraph repository |
| `profilers/flamegraphs` | `--minwidth` "omit frames < N%" | `flamegraph.pl` usage: pixels by default, percent only with a `%` suffix |
| `profilers/hardware-counters` | "ocperf (OpenCL Perf Events)", `pip install ocperf` | ocperf is pmu-tools' wrapper around perf with Intel event names; the README offers `pip install pmu-tools` or running from a clone |
| `profilers/hardware-counters` | PAPI example with `PAPI_start_counters` / `PAPI_stop_counters` | the old high-level API; revised in PAPI 6.0, not declared in the current `papi.h` (`PAPI_hl_region_begin`/`_end` instead) |
| `profilers/heaptrack` | `heaptrack_print -p 10` (top 10), `-f` (flame graph), `--min-cost`, `-s` (summary) | `heaptrack_print.cpp`: `-p` is the boolean `--print-peaks`, the count is `-n`/`--peak-limit`; `-f` is `--file`, the flame graph is `-F`/`--print-flamegraph`; `--min-cost` does not exist; `-s` is `--sub-peak-limit` |
| `profilers/intel-vtune-amd-uprof` | `vtune -collect microarchitecture-exploration` | the user guide's command-line analysis name is `uarch-exploration` |
| `profilers/intel-vtune-amd-uprof` | `AMDuProfCLI collect --config tbp|assess|memory` | could not be confirmed (AMD's page was not retrievable); left out |
| `profilers/strace-ltrace` | `strace -f -p ./myapp` | `-p` takes a process id |
| `observability/ebpf` | bpftrace `args->filename` | current documentation uses `args.filename` |

### Books

| Book | Statement or practice | What the primary source says |
|---|---|---|
| C++ Ultra Low Latency - Multi-threading and Hotpaths | times intervals with `std::chrono::high_resolution_clock` | [time.clock.hires]: it may be a synonym for `system_clock`, which is not steady; the skill uses `steady_clock` or `clock_gettime` and says to verify on the target |
| C++ High Performance (second edition) | points readers to quick-bench.com for microbenchmarks without the caveats of a shared machine | not an error; the skill adds the machine-state requirements from the Google Benchmark documentation |
| Modern C++ Benchmarks and Tools Arsenal | Valgrind tool table and perf basics | consistent with the Valgrind manual and perf manual as far as read |

### Master guideline

- "Quill / NanoLog (sub-microsecond async loggers)": the figure is the authors' own benchmark and is not
  repeated; NanoLog has had no commit since 2020-12-22, which the skill states.
- "DogStatsD (UDP metrics emission ideal for low-overhead hot-path reporting)": a UDP send is a system
  call per datagram; the skill keeps emission on a management thread.
- "dotMemory" is a .NET tool and is not named in the kit (and the kit checker rejects that word family).
- `perf c2c`, `runqlat`, `funclatency`, `perf sched`: confirmed against their manuals. `perf lock` is
  documented for kernel locks, so the skill routes user-space mutex contention to futex tracing and
  off-CPU stacks.
- All other tools the guideline lists for items 17 and 19, Part III and Part VI exist and are covered
  with their version and state, except as listed in section 6.

## 6. Left unconfirmed, and decisions

| Item | State |
|---|---|
| AMD uProf: version, licence, command line | **unconfirmed**: amd.com returned only navigation to two fetchers. The skill says so and gives the kernel-documented IBS route through perf instead |
| Intel VTune licence terms and price | the product page states no price and the download page shows a licence agreement; the skill reports exactly that and gives no "free" claim. Exact `vtune -collect` command lines were not verified and are not printed |
| Mytkowicz et al. (ASPLOS 2009): the paper's content | the bibliographic record was confirmed, the text was not retrievable (HTTP 403); the skill cites it as the reference on measurement bias and quotes nothing from it |
| Yasin (ISPASS 2014): the paper's text | bibliographic record confirmed; category descriptions were taken from the kernel's perf documentation |
| Tracy manual (PDF) | not re-read; statements about Tracy are limited to what `Tracy.hpp`, the client source, README and LICENSE show, and to the compiled example |
| `LFENCE` on AMD as an ordering instruction | marked "not verified here" in the text |
| macOS and Windows clocks and DTrace restrictions on macOS | marked as not verified |
| LTTng buffer overflow modes, Perfetto buffer fill policy | named as existing in the tools' documentation, not examined |
| bcc `funclatency` path form for a user binary | the manual's only user-space example is `c:read`; the skill says to check `-h` on the target |

Decisions for the coordinator:

- Root files: `THIRD-PARTY-NOTICES.md` needs no code notice for this skill (nothing imported). The
  skill pack and the four books are listed in the skill's `NOTICE.md` as consulted.
- `README.md`, `CHANGELOG.md`, `docs/roadmap.md` and the version files should list the new skill.
- `low-latency-hpc-engineering/references/profiling-methodology.md` says "a dedicated profiling-tools
  skill owns each tool in depth": it can now point to `.claude/skills/cpp-profiling-observability/SKILL.md`.
- SKILL.md names the `cpp-debugging` skill in prose only, as instructed; a path reference can be added
  once that skill is final.
- `eng/check-kit.sh` needs no exception for this skill.

## Addendum (2026-11-30)

Two corrections found while writing the Rust kit's profiling skill, checked again here:

- `flame-graphs.md`: hotspot v1.6.0 was published on 2026-02-27, not 2026-05-12 (GitHub releases API
  for KDAB/hotspot).
- `ebpf-and-tracing.md`: the `delete` warning. bpftrace v0.27.1 `docs/stdlib.md` says a warning comes
  when the result is discarded and the deletion fails; the master branch's `docs/stdlib.md` warns
  whenever the result is unused. The text now gives both and recommends `_ = delete(...)`, which
  v0.27.1's `docs/language.md` documents as the discard expression.

## Final revision (2026-11-30)

Second, independent read of every file, start to end, with the riskiest claims fetched again today:
the perf manual at tag v7.3 (perf-record, perf-stat, perf-amd-ibs, perf-c2c, also perf-record at
v6.18, v6.19 and v7.0), `sysctl/kernel.rst` at v7.3, the x86-64 vDSO linker script at v7.3, vdso(7),
perf_event_open(2), bpftrace v0.27.1 `docs/stdlib.md` and `docs/language.md`, the OpenTelemetry C++
v1.30.0 `tracer_provider.h`, AMD's uProf product page, and the renamed DTrace repository. No
merge-conflict markers, separator lines or repeated paragraphs; the repeated lines are the MSVC
`#pragma warning` in two self-contained programs and two similar Tracy and Perfetto functions.

### Changes

| File | Was | Is now | Source |
|---|---|---|---|
| `profilers-and-instrumentation.md` section 3, `SKILL.md` | AMD uProf "**unconfirmed**": version, licence and command line not retrievable | resolved: the product page states uProf 6.0 of 2026-11-05, "a performance analysis tool-suite for x86 based applications running on Windows, Linux, and FreeBSD", downloads behind AMD's end-user licence agreement, no price stated. The user guide (57368) still could not be read as text (the site serves a script shell), so no `AMDuProfCLI` command line is printed, as for VTune | https://www.amd.com/en/developer/uprof.html, read 2026-11-30 |
| `latency-measurement.md` section 5 | the vDSO "exports `__vdso_clock_gettime`, `__vdso_gettimeofday`, `__vdso_time`, `__vdso_getcpu` and `__vdso_clock_getres` (vdso(7))" | the four that vdso(7) lists, and "in current kernels also `__vdso_clock_getres` and `__vdso_getrandom`" with the kernel source as the reference | vdso(7) x86-64 table (four symbols); `arch/x86/entry/vdso/vdso64/vdso64.lds.S` at v7.3 |
| `linux-perf.md` section 7 | "IBS has no user/kernel filter, so it needs `CAP_PERFMON` or `CAP_SYS_ADMIN`" | the manual's general rule, plus the 7.3 page's user-only profiles with `ibs_op/swfilt=1/u` (software filter, up to Zen 5) and `ibs_op//u` (hardware filter, Zen 6 onward) | `perf-amd-ibs.txt` at v7.3 |
| same, section 6 | "`fp,defer` (recent perf)" | perf 6.19 and later | `perf-record.txt`: absent at v6.18, present at v6.19, v7.0, v7.3 |
| `ebpf-and-tracing.md` section 2 | a connection with retransmits "has a tail latency of at least the retransmission timeout" | a retransmission follows loss detection, which takes at least a round trip and much longer when the retransmission timer must expire | fast retransmit and tail loss probes recover without waiting for the timer (RFC 8985); the old sentence was true only for timer-driven recovery |
| same, section 4 | "a kernel-facing skill of the kit is the place for it" | the path `.claude/skills/cpp-os-kernel-tuning/references/kernel-side-programming.md` | the skill now exists |
| same, section 6 | Oracle's `dtrace-utils`, github.com/oracle/dtrace-utils | github.com/oracle/dtrace (formerly `dtrace-utils`, the old address redirects); quote from its README | GitHub, 2026-11-30 |
| `method-and-benchmarking.md` | nanobench example headed "nanobench 4.3"; bootstrap program "run on GCC and Clang" | "nanobench 4.6" (the version it was compiled against); run on all three compilers, same intervals | Compiler Explorer library list (`nanobench` 460); MSVC run of 2026-11-30 |
| `logging-and-telemetry.md` | "spdlog is the most widely used C++ logger" | removed | popularity claim without a source |
| same, Quill example | `std::size_t` without `<cstddef>` | `#include <cstddef>` | `.claude/rules/coding-style.md` (include what you use) |
| same, binary logger and metrics | MSVC compile only | compiled and run on MSVC 19.51 | Compiler Explorer now executes MSVC programs |
| same, `{fmt}` and metrics examples | `fwrite`/`fputc` results ignored | checked, part of the exit status | `.claude/rules/error-handling.md` |
| same, StatsD client | two `close` results ignored | one `close_socket()` that reports a failure | close(2); the kit's error-handling rule |
| same, OpenTelemetry fragment | `ForceFlush()` result ignored | checked; `main` returns 1 when spans were not flushed | `ForceFlush` returns `bool` (`sdk/include/opentelemetry/sdk/trace/tracer_provider.h` at v1.30.0) |
| `latency-measurement.md`, HdrHistogram example | the 9 500 `hdr_record_value` and `hdr_record_corrected_value` calls in the loop unchecked | each checked | the file's own rule (a value above the range is rejected silently) |
| `profilers-and-instrumentation.md`, `perf_event_open` example | the three `ioctl` calls and the `close` calls unchecked | `ioctl` results part of the success test (a counter never enabled reads as zero); `close_all()` reports failures | perf_event_open(2), ioctl(2), close(2) |
| `investigation-playbook.md` | "uses `compare.cpp`" (no file of that name); "garbage in a shared cache line"; scheduling causes pointed only to the overview file | "the bootstrap comparison program of `method-and-benchmarking.md` (section 8)"; "another thread writing to a cache line the hot thread reads (`perf c2c`)"; `.claude/skills/cpp-os-kernel-tuning/SKILL.md` first | wording; kit layout |
| `SKILL.md` | `cpp-debugging` named in prose without a path; related skills by bare name; no `cpp-os-kernel-tuning`; "portable ones were also compiled on MSVC" | paths throughout, `cpp-os-kernel-tuning` and `cpp-debugging` added; "compiled and run on MSVC" | REVISE.md item 6 |

`assert` with a side effect: none. The only `assert`s (the latency recorder) read the histograms; the
program was rebuilt with `-DNDEBUG` on GCC, Clang and MSVC without warnings and ran.

### Re-verified and found correct

`perf_event_paranoid` default 2 and its four levels (v7.3 `kernel.rst`); `perf record` default 4000 Hz
(FACTS.md); `--call-graph lbr`: Haswell, user space only, not with branch stack sampling; the 8192-byte
DWARF stack copy; `perf stat --topdown` and the `tma_frontend_bound_group` drill-down; `perf c2c` "not
supported on Zen3"; `perf_event_open` permission text (`CAP_PERFMON`, ptrace check on older
kernels); bpftrace 0.27.1: `delete(map, key)` and its warning, `begin`, the `cpp:` uprobe qualifier,
"the only way to know is to experiment", `dw_ustack` unstable and x86-64 only; the vDSO and clock
statements against clock_gettime(2) and vdso(7). Everything else was read against the sources of the
first pass and is consistent with `FACTS.md` (`toplev -l2`, `perf lock` kernel locks only, heaptrack
`-n`/`-F` and no `--min-cost`, hotspot v1.6.0 of 2026-02-27, bpftrace `args.field`).

### Compiled on 2026-11-30

| Program | GCC 16.2 | Clang 23.1 | MSVC 19.51 | Other |
|---|---|---|---|---|
| latency recorder (text changed) | run; also `-DNDEBUG` | run; also `-DNDEBUG` | compiled and run, same table; also `/DNDEBUG` | |
| HdrHistogram_c example (changed) | built with the 0.12.1 sources (the first pass's CMake script), run: 270 440 bytes, p99 100 031 and 400 031 743 ns, counts 9 501 and 10 000 | same | | |
| bootstrap comparison | | | compiled and run, same intervals as GCC and Clang | |
| nanobench example (comment changed) | | run against nanobench 4.6.0 | | |
| Quill example (changed) | run at `-O0` (`-O2` and `-O1` exceeded the time limit) | run at `-O1` (`-O2` exceeded it) | | Quill 13.1.0 |
| `{fmt}` example (changed) | run | run | | fmt 12.0.0 |
| binary logger | | | compiled and run | |
| metrics with Prometheus text (changed) | run, ASan+UBSan clean | run, TSan clean | compiled and run | |
| StatsD client (changed) | run, 15 sent and 14 refused; ASan+UBSan clean | run | | |
| `perf_event_open` group (changed) | run (refused in the sandbox, as before); ASan+UBSan clean | run | | |

The OpenTelemetry fragment remains not compiled (library not available); its one change was checked
against the v1.30.0 header.

### Disagreements found outside this skill (for the coordinator)

- `low-latency-hpc-engineering/references/profiling-methodology.md` prints
  `AMDuProfCLI info --list collect-configs` and `AMDuProfCLI collect --config tbp -o out ./app`; its
  log cites the uProf user guide 57368, which this revision could not read as text. Not contradicted,
  not confirmed here.
- The same file names the heaptrack output `heaptrack.app.*.gz`; heaptrack writes `.zst` when built
  with zstd (this skill's examples use `.zst`). Both suffixes exist; consider "`.zst` or `.gz`".
