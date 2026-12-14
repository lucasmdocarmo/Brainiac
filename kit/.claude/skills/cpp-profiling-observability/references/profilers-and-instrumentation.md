# Other profilers, instrumentation libraries and hardware counters from code

The tools beside perf and eBPF: the vendor profilers, the Valgrind tools, heap profilers, the
gperftools sampler, the frame-style instrumentation libraries Tracy and Perfetto, and reading
hardware counters from inside the program. For each: what its own documentation says it does, its
version and licence state on 2026-11-27, what it costs the program, and when to pick it. Two
programs were compiled and run, one was checked against its SDK header only; this is stated next to
each. Shell commands were not executed here.

## 1. Choosing

| Need | Tool | Why not the others |
|---|---|---|
| where CPU time goes, production-like load | `perf record`, samply, VTune hotspots, gperftools | Valgrind is tens of times slower and serialises threads |
| why cycles are wasted (top-down), per function | VTune Microarchitecture Exploration, `toplev`, `perf stat --topdown` | needs the vendor's event formulas |
| exact instruction and call counts, reproducible | Callgrind / Cachegrind | sampling is statistical; counts from Valgrind are of a simulated run |
| who allocates, how much, what is still live | heaptrack; Massif or DHAT when Valgrind's slowdown is acceptable | CPU profilers only show `malloc` when it is hot |
| the timeline of one process: zones, frames, locks, plots | Tracy | sampling cannot show one slow frame |
| a timeline joined with kernel scheduling, many processes | Perfetto | Tracy is one application at a time |
| counters around one region, in a test or benchmark | `perf_event_open` directly, or PAPI | external tools measure the whole process |
| time of a small function, compared between versions | Google Benchmark, nanobench (`references/method-and-benchmarking.md`) | a profiler does not give a comparable number |

## 2. Intel VTune Profiler

Intel's profiler for x86. From Intel's product page and user guide (2026-11-27): the newest version
named is 2026.2; it is available as a stand-alone download and as part of the Intel oneAPI toolkit;
host operating systems are Windows and Linux. The download page presents Intel's software licence
agreement to accept; neither page states a price, so read the licence that comes with the version you
install before using it at work.

Analysis types listed in the user guide, with the command-line names it gives:

| Analysis | Command-line name | Use |
|---|---|---|
| Performance Snapshot | | a first overview that suggests which analysis to run |
| Hotspots | `hotspots` | where CPU time goes; the guide describes user-mode sampling and hardware event-based sampling as collection methods |
| Microarchitecture Exploration | `uarch-exploration` | the top-down tree with the vendor's formulas, per function and per source line |
| Memory Access | `memory-access` | cache misses by data object, bandwidth, NUMA |
| Threading | `threading` | waits and lock contention with the synchronisation object and the stack |
| Memory Consumption, Input and Output, HPC Performance Characterization, System Overview, Hybrid CPU, accelerator analyses | | see the guide |

What it adds over perf: the complete top-down hierarchy attributed to source lines, wait and lock
analysis for user-space synchronisation, and a GUI that correlates threads over time. Hardware
event-based sampling uses the same PMU and is subject to the same kernel permission settings as perf
(`references/linux-perf.md`, section 2). The exact command lines (`vtune -collect ...`) were not
verified for this skill: take them from `vtune -help` on the installed version.

## 3. AMD uProf

AMD's profiler for its processors. AMD's product page (read on 2026-11-30) describes AMD uProf as "a
performance analysis tool-suite for x86 based applications running on Windows, Linux, and FreeBSD
operating systems" that "provides performance metrics for AMD 'Zen'-based processors and AMD
Instinct MI Series accelerators"; the newest version is 6.0, released 2026-11-05, offered as
Windows, Linux (archive, `.deb`, `.rpm`) and FreeBSD downloads behind AMD's end-user licence
agreement. The page states no price; read the licence of the version you install before using it at
work. Its user guide (document 57368 on docs.amd.com) could not be read as text, so no `AMDuProfCLI`
command line is printed here: take it from the guide or `AMDuProfCLI --help` on the installed
version. The hardware feature it relies on is documented by the Linux kernel: Instruction-Based
Sampling gives precise samples with data-cache and TLB hit or miss, miss latency and data source per
sampled operation, and `perf` exposes it as `ibs_op` and `ibs_fetch` (`references/linux-perf.md`,
section 7). On an AMD machine, `perf` with IBS, `perf mem` and `perf c2c` are a route that needs no
vendor tool.

## 4. Valgrind: Callgrind, Cachegrind, Massif, DHAT

Valgrind 3.28.0 (2026-10-23, GNU GPL version 3) runs the program on a synthetic CPU. Two facts from its manual
decide when it fits:

- **It is slow**: the minimum overhead without instrumentation is "around 4" times; Memcheck is
  given as 10 to 50 times; Callgrind's chapter adds that cache and branch simulation cost a further
  factor of about two. The manual gives no single figure for the profiling tools: measure on your
  program.
- **It runs one thread at a time**: "Valgrind serialises execution so that only one (kernel)
  thread is running at a time". Timing, contention and anything scheduling-dependent are not those
  of the real program.

So: no timing conclusions from Valgrind. What it gives that nothing else does is *exact, repeatable
counts*. The Cachegrind chapter makes the argument: execution time varies between identical runs and
with memory layout, while instruction counts are "highly reproducible". That makes them the best
signal for small regressions in CI (`references/investigation-playbook.md`).

| Tool | Measures | Run | Read with |
|---|---|---|---|
| Cachegrind | instructions executed per function and line; optionally simulated cache and branch behaviour | `valgrind --tool=cachegrind ./app` (cache simulation is off by default: `--cache-sim=yes`, `--branch-sim=yes`) | `cg_annotate cachegrind.out.<pid>`; `cg_annotate` can also diff two files; `cg_diff`, `cg_merge` |
| Callgrind | the same plus the call graph: inclusive cost, call counts | `valgrind --tool=callgrind ./app`; `--dump-instr=yes` for instruction-level annotation, `--collect-jumps=yes` for jumps, `--separate-threads=yes` | `callgrind_annotate callgrind.out.<pid>`; KCachegrind for the graph and annotated source |
| Massif | heap size over time with the allocation sites at each snapshot | `valgrind --tool=massif ./app`; `--time-unit=B` to use bytes allocated as the time axis; `--pages-as-heap=yes` to count all mapped pages; `--stacks=yes` to include stacks | `ms_print massif.out.<pid>`; massif-visualizer |
| DHAT | per allocation site: bytes, lifetimes, how much of each block was read and written | `valgrind --tool=dhat ./app` | the viewer shipped with Valgrind (`dh_view.html`) |

Limiting what is measured (Callgrind): start with `--instr-atstart=no` and switch on with
`callgrind_control -i on`, or bracket code with the client requests
`CALLGRIND_START_INSTRUMENTATION` / `CALLGRIND_STOP_INSTRUMENTATION` and `CALLGRIND_TOGGLE_COLLECT`
from `<valgrind/callgrind.h>`, or name a function with `--toggle-collect=<function>`.

Limits to state with any result:

- The simulated cache is a model with the sizes you give or it detects; it is not the machine's
  hierarchy with its prefetchers. Use hardware counters for cache conclusions.
- An instruction count is not time: one cache-missing load costs more than a hundred additions.
  Counts detect *change*; perf explains *cost*.
- The manual notes that Massif by default records a new peak only when it exceeds the previous one
  by 1 %, and assumes 8 bytes of administrative overhead per block: both are options.
- Valgrind sees only allocations that go through the functions it intercepts; an arena or pool that
  carves its own memory is one block to it (the same holds for heaptrack).

## 5. heaptrack

heaptrack (KDE; v1.5.0 is the last tagged release, of 2023-09-29, with commits to 2026-11-26)
records every call to the allocation functions with a stack trace and analyses the result
afterwards. Its README lists what it finds: memory footprint hot spots, leaks, allocation hot spots
(sites with many calls) and temporary allocations (freed directly after allocation).

```bash
heaptrack ./app args                         # writes heaptrack.app.<pid>.<ext> (compressed)
heaptrack --pid <pid>                        # attach to a running process (needs gdb)
heaptrack_print heaptrack.app.12345.zst | less
heaptrack_print -n 20 file.zst               # --peak-limit: number of entries per list (default 10)
heaptrack_print --print-leaks file.zst
heaptrack_print -F stacks.folded file.zst    # --print-flamegraph: folded stacks for flamegraph.pl
heaptrack_print -M massif.out file.zst       # --print-massif: a file in Massif's format
heaptrack_print -d other.zst file.zst        # --diff: the differences to another profile
heaptrack_gui file.zst
```

(Options from `heaptrack_print.cpp` in the repository. The flame graph is by allocation count by
default; `--flamegraph-cost-type` selects another cost.)

For a hot path the "allocation hot spots" and "temporary allocations" views matter more than the
peak: they are the calls to remove. It interposes the allocation functions in the running process
instead of emulating the CPU as Valgrind does, and takes a stack trace for every allocation, so an
allocation-heavy program slows down: do not read latency from a heaptrack run. It sees
what goes through the interposed `malloc` family; memory obtained with `mmap` directly, or carved
from an arena, is invisible. The allocation strategy itself:
`.claude/skills/cpp-memory-allocators/SKILL.md`.

Other allocation profilers named by the master guideline, with their state: Bytehound (last release
0.11.0 in 2022; not examined further); jemalloc's own heap profiling and gperftools' heap profiler
(`HEAPPROFILE`), both tied to using that allocator
(`.claude/skills/cpp-memory-allocators/references/replacement-allocators.md`); LeakSanitizer, which
is a leak detector for test builds and not a profiler (`.claude/skills/cpp-testing/SKILL.md`).

## 6. gperftools CPU profiler

gperftools 2.19.3 (2026-11-10, BSD-style licence) contains a sampling CPU profiler that lives inside the
process:

- link `-lprofiler` (or preload the library), which only inserts the code;
- start it with the environment variable `CPUPROFILE=<file>`, optionally toggled by a signal with
  `CPUPROFILESIGNAL=<n>`, or bracket code with `ProfilerStart(file)` and `ProfilerStop()` from
  `<gperftools/profiler.h>`;
- `CPUPROFILE_FREQUENCY` sets samples per second (default 100); it samples with `ITIMER_PROF`
  unless `CPUPROFILE_REALTIME` is set;
- analyse with `pprof`, which is no longer shipped with gperftools: the README says the original
  was removed in favour of the Go implementation at github.com/google/pprof.

Its documentation warns against shipping profiler-linked binaries to production, because any user
can switch profiling on through the environment. Use it when you want to profile exactly one phase
selected by the program, or where `perf` is unavailable. It is timer-based: it has no hardware
events and no kernel stacks.

## 7. Tracy

Tracy (Bartosz Taudul; 0.15 of 2026-11-05, BSD-3-Clause) is an instrumentation profiler with a
live viewer: the client library in the program records zones, frames, plots, messages, lock events
and allocations and sends them over a socket to the profiler application, which shows a
nanosecond-resolution timeline per thread. Its README calls it a hybrid frame and sampling profiler:
the sampling side and its privilege requirements are described in the manual.

Integration: add `public/TracyClient.cpp` to the build, put `public` on the include path, define
`TRACY_ENABLE` for the whole program. Without `TRACY_ENABLE` every macro expands to nothing, so the
instrumentation can stay in the source. `TRACY_ON_DEMAND` is the documented switch for a client
that should not collect until a viewer connects; the details of what is retained before a connection
are in the manual (a PDF in the releases, not re-read here).

```cpp
// C++20, Tracy 0.15 client (build with TRACY_ENABLE defined, link TracyClient.cpp)
#include <tracy/Tracy.hpp>

#include <cstdint>
#include <cstdio>
#include <mutex>
#include <numeric>
#include <thread>
#include <vector>

namespace
{
TracyLockable(std::mutex, book_mutex); // a std::mutex whose waits and holds appear on the timeline
std::uint64_t book_total = 0;

[[nodiscard]] std::uint64_t price_batch(const std::vector<std::uint32_t>& quantities)
{
    ZoneScopedN("price_batch");                                   // a named zone: this scope on the timeline
    ZoneValue(static_cast<std::uint64_t>(quantities.size())); // a number attached to this zone
    return std::accumulate(quantities.begin(), quantities.end(), std::uint64_t{0});
}

void publish(std::uint64_t value)
{
    ZoneScoped; // named after the enclosing function
    const std::lock_guard lock{book_mutex};
    book_total += value;
}
} // namespace

int main()
{
    std::vector<std::uint32_t> quantities(4096);
    std::iota(quantities.begin(), quantities.end(), 1U);

    std::thread worker([&] {
        tracy::SetThreadName("pricing");
        for (int cycle = 0; cycle < 100; ++cycle)
        {
            const std::uint64_t value = price_batch(quantities);
            publish(value);
            TracyPlot("batch value", static_cast<std::int64_t>(value)); // a plotted time series
            FrameMarkNamed("pricing cycle");                             // one cycle = one frame
        }
        TracyMessageL("pricing finished"); // a string literal on the timeline
    });
    worker.join();

    std::printf("total=%llu\n", static_cast<unsigned long long>(book_total));
    return book_total != 0 ? 0 : 1;
}
```

Built with the Tracy 0.15 client sources (`TracyClient.cpp` and the headers it includes, sent with
the example through Compiler Explorer's CMake mode because the library is not in its list), with
`TRACY_ENABLE` defined, `-std=c++20 -Wall -Wextra -Wpedantic -Werror`, on GCC 16.2 and Clang 23.1, and
run with no viewer attached (exit 0); also built and run with `TRACY_ENABLE` and `TRACY_ON_DEMAND`
on GCC.

The macros used, from `public/tracy/Tracy.hpp` at v0.15.0:

| Macro | Records |
|---|---|
| `ZoneScoped`, `ZoneScopedN("name")` | a zone for the enclosing scope; the source location is a static constant |
| `ZoneText(ptr, len)`, `ZoneValue(n)`, `ZoneColor(c)` | data attached to the current zone |
| `ZoneNamedN(var, "name", active)`, `ZoneTransientN(var, name, active)` | a zone with an explicit variable; the transient form takes a run-time name and copies the strings each time |
| `FrameMark`, `FrameMarkNamed("name")` | a frame boundary; for a server, one iteration of the main loop or one message |
| `TracyPlot("name", value)` | a time series |
| `TracyMessageL("literal")` | a message on the timeline |
| `TracyLockable(type, name)` | a lock whose waits and holds are shown per thread |
| `TracyAlloc(ptr, size)`, `TracyFree(ptr)` | allocation events for a memory view (typically from `operator new`/`delete` overloads) |
| `tracy::SetThreadName("name")` | the thread's label |

Cost and trade-offs:

- A zone records an event with a timestamp at entry and another at exit. That is small against a function of
  microseconds and large against one of twenty nanoseconds. Instrument stages (parse, risk check,
  encode, send), not leaf helpers. Measure the difference between the build with and without
  `TRACY_ENABLE` on your own latency benchmark before quoting an overhead.
- Collected data is buffered in the client and transmitted by a client thread: the program uses
  more memory and a network socket while profiled. That is a development and test tool
  configuration; decide deliberately whether a profiling build may ever run in production.
- `ZoneScopedN` requires a string literal; names built at run time need the transient macros,
  which cost more.
- `TracyLockable` changes the mutex type: code that names `std::mutex` explicitly has to follow.
- The viewer is a separate program built from the same repository; use the viewer of the same
  release as the client sources.

## 8. Perfetto

Perfetto (Google; v59.1 of 2026-10-27, Apache-2.0) is a tracing system: its README describes it as
tools for recording, visualising and analysing traces, the default tracing system of Android and
Chromium, with system-wide recording on Android and Linux and the SDK, UI and trace processor also
on macOS and Windows. For a C++ service it offers:

- **the Tracing SDK**, "a C++17 library" in two amalgamated files (`perfetto.h`, `perfetto.cc`,
  from `perfetto-cpp-sdk-src.zip` of a release), to emit *track events*: slices (scoped or
  begin/end), counters and flows;
- **two backends**: in-process (the program records into its own buffer and writes the trace), and
  system (events go to the `traced` daemon and are merged with kernel data such as scheduling on one
  timeline);
- **the UI** at ui.perfetto.dev (it opens a trace file locally in the browser) and the **trace
  processor**, which loads a trace into tables that are queried with SQL.

```cpp
// C++17 or later, Perfetto SDK v59 (perfetto.h and perfetto.cc from perfetto-cpp-sdk-src.zip)
#include <perfetto.h>

#include <cstdint>
#include <cstdio>
#include <memory>
#include <numeric>
#include <vector>

// Categories are declared once; each can be switched on or off in the trace configuration.
PERFETTO_DEFINE_CATEGORIES(perfetto::Category("pricing").SetDescription("Pricing engine"),
                           perfetto::Category("io").SetDescription("Market data and order entry"));
PERFETTO_TRACK_EVENT_STATIC_STORAGE();

namespace
{
[[nodiscard]] std::uint64_t price_batch(const std::vector<std::uint32_t>& quantities)
{
    // A slice from here to the end of the scope, with one annotation shown in the UI.
    TRACE_EVENT("pricing", "price_batch", "size", quantities.size());
    return std::accumulate(quantities.begin(), quantities.end(), std::uint64_t{0});
}
} // namespace

int main()
{
    perfetto::TracingInitArgs args;
    args.backends |= perfetto::kInProcessBackend; // record inside this process, no daemon needed
    perfetto::Tracing::Initialize(args);
    perfetto::TrackEvent::Register();

    perfetto::TraceConfig config;
    config.add_buffers()->set_size_kb(1024); // the in-memory trace buffer
    config.add_data_sources()->mutable_config()->set_name("track_event");

    std::unique_ptr<perfetto::TracingSession> session = perfetto::Tracing::NewTrace();
    session->Setup(config);
    session->StartBlocking();

    std::vector<std::uint32_t> quantities(4096);
    std::iota(quantities.begin(), quantities.end(), 1U);
    std::uint64_t total = 0;
    for (int cycle = 0; cycle < 100; ++cycle)
    {
        TRACE_EVENT_BEGIN("io", "cycle"); // for a span that does not match a scope
        total += price_batch(quantities);
        TRACE_COUNTER("pricing", "running_total", static_cast<std::int64_t>(total));
        TRACE_EVENT_END("io");
    }

    perfetto::TrackEvent::Flush(); // this thread's events reach the buffer
    session->StopBlocking();
    const std::vector<char> trace = session->ReadTraceBlocking(); // protobuf: open it in ui.perfetto.dev

    std::printf("total=%llu trace_bytes=%zu\n", static_cast<unsigned long long>(total), trace.size());
    return trace.empty() ? 1 : 0;
}
```

**Not compiled.** The SDK is 11.8 MB of source, above what the compile service accepts in one
request. Every type, function and macro in the example was checked against `perfetto.h` of v59.1
(`Tracing::Initialize`, `TrackEvent::Register`, `Tracing::NewTrace`, `TracingSession::Setup`,
`StartBlocking`, `StopBlocking`, `ReadTraceBlocking`, `TrackEvent::Flush`, `TraceConfig::add_buffers`,
`set_size_kb`, `add_data_sources`, `mutable_config`, `set_name`, `TRACE_EVENT`, `TRACE_EVENT_BEGIN`,
`TRACE_EVENT_END`, `TRACE_COUNTER`, `PERFETTO_DEFINE_CATEGORIES`,
`PERFETTO_TRACK_EVENT_STATIC_STORAGE`) and against the SDK documentation. Compile it in the target
repository before relying on it.

From the documentation:

- Each category can be enabled or disabled per tracing session in the trace configuration, so
  events stay compiled in and are switched on when a session asks for them.
- `TRACE_EVENT_END` closes the most recent event begun on the same thread; begin and end in
  different functions is discouraged because an unrelated event can be closed instead.
- Event names and categories are expected to be static strings; up to two debug annotations can be
  attached inline, and typed arguments are possible through protobuf fields.
- A full in-memory buffer either stops recording or overwrites the oldest data, depending on the
  buffer's fill policy in the configuration (see the configuration documentation; not examined
  here).

Tracy or Perfetto: Tracy for interactive, single-process, low-level work with a live view; Perfetto
when the trace must include the kernel's scheduling view, several processes, or be collected
unattended and queried later. Both are instrumentation: the advice on what to instrument is the
same.

## 9. Hardware counters from inside the program

External tools count over a process or a thread. To count over one *region* (one handler, one
benchmark iteration) the program opens the counters itself with `perf_event_open(2)`.

```cpp
// C++20, Linux
#include <linux/perf_event.h>
#include <sys/ioctl.h>
#include <sys/syscall.h>
#include <unistd.h>

#include <array>
#include <cerrno>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <numeric>
#include <vector>

namespace
{
// glibc has no wrapper for this system call.
[[nodiscard]] int perf_event_open(perf_event_attr& attr, pid_t pid, int cpu, int group_fd, unsigned long flags) noexcept
{
    return static_cast<int>(syscall(SYS_perf_event_open, &attr, pid, cpu, group_fd, flags));
}

[[nodiscard]] int open_counter(std::uint64_t config, int group_fd) noexcept
{
    perf_event_attr attr{};
    attr.type = PERF_TYPE_HARDWARE;
    attr.size = sizeof(attr);
    attr.config = config;
    attr.disabled = group_fd == -1 ? 1 : 0; // the leader starts disabled; members follow the leader
    attr.exclude_kernel = 1;                // user space only: allowed at perf_event_paranoid 2
    attr.exclude_hv = 1;
    attr.read_format = PERF_FORMAT_GROUP | PERF_FORMAT_TOTAL_TIME_ENABLED | PERF_FORMAT_TOTAL_TIME_RUNNING;
    return perf_event_open(attr, 0, -1, group_fd, PERF_FLAG_FD_CLOEXEC); // this thread, any CPU
}

// What read() on a group leader returns with the read_format above.
struct GroupReading
{
    std::uint64_t count;
    std::uint64_t time_enabled;
    std::uint64_t time_running;
    std::array<std::uint64_t, 4> value;
};

// close(2) releases the descriptor even when it reports an error and must not be retried; the
// failure is reported, not dropped.
void close_all(const std::array<int, 4>& fds) noexcept
{
    for (const int fd : fds)
    {
        if (fd != -1 && close(fd) != 0)
        {
            std::perror("close");
        }
    }
}
} // namespace

int main()
{
    constexpr std::array<std::uint64_t, 4> events{PERF_COUNT_HW_CPU_CYCLES, PERF_COUNT_HW_INSTRUCTIONS,
                                                  PERF_COUNT_HW_BRANCH_INSTRUCTIONS, PERF_COUNT_HW_BRANCH_MISSES};
    std::array<int, 4> fds{-1, -1, -1, -1};
    for (std::size_t i = 0; i < events.size(); ++i)
    {
        fds[i] = open_counter(events[i], i == 0 ? -1 : fds[0]);
        if (fds[i] == -1)
        {
            // EACCES or EPERM: perf_event_paranoid or a container policy. ENOENT: no PMU (many VMs).
            std::printf("counters unavailable here: %s\n", std::strerror(errno));
            close_all(fds);
            return 0;
        }
    }

    std::vector<std::uint32_t> data(1U << 20);
    std::iota(data.begin(), data.end(), 0U);

    // Each ioctl is checked: a counter that was never enabled would read as zero, not as an error.
    const bool started = ioctl(fds[0], PERF_EVENT_IOC_RESET, PERF_IOC_FLAG_GROUP) == 0 &&
                         ioctl(fds[0], PERF_EVENT_IOC_ENABLE, PERF_IOC_FLAG_GROUP) == 0;
    std::uint64_t sum = 0;
    for (const std::uint32_t x : data)
    {
        sum += (x & 1U) != 0 ? x : 0U;
    }
    const bool stopped = ioctl(fds[0], PERF_EVENT_IOC_DISABLE, PERF_IOC_FLAG_GROUP) == 0;

    GroupReading r{};
    const bool ok = started && stopped && read(fds[0], &r, sizeof(r)) == static_cast<ssize_t>(sizeof(r)) &&
                    r.count == events.size();
    close_all(fds);
    if (!ok)
    {
        std::printf("enabling, disabling or reading the counter group failed\n");
        return 1;
    }
    // time_running below time_enabled means the group shared the PMU and the counts are partial.
    std::printf("sum=%llu cycles=%llu instructions=%llu branches=%llu misses=%llu ipc=%.2f running=%llu/%llu ns\n",
                static_cast<unsigned long long>(sum), static_cast<unsigned long long>(r.value[0]),
                static_cast<unsigned long long>(r.value[1]), static_cast<unsigned long long>(r.value[2]),
                static_cast<unsigned long long>(r.value[3]),
                r.value[0] != 0 ? static_cast<double>(r.value[1]) / static_cast<double>(r.value[0]) : 0.0,
                static_cast<unsigned long long>(r.time_running), static_cast<unsigned long long>(r.time_enabled));
    return 0;
}
```

Compiled without warnings on GCC 16.2 and Clang 23.1 (`-std=c++20 -O2 -Wall -Wextra -Wpedantic
-Werror`) and run on Compiler Explorer, where the sandbox refuses the system call: the program
printed "counters unavailable here: Permission denied" and exited 0. The counting path therefore
compiled but did not execute here; run it on a machine with PMU access before trusting it.

Points from perf_event_open(2):

- `pid = 0, cpu = -1` measures the calling thread on any CPU. Opening a counter for another
  process is governed by `CAP_PERFMON` (or a ptrace access check on older kernels).
- A **group** (members opened with the leader's descriptor as `group_fd`) is scheduled onto the PMU
  as a unit, so the members' values belong to the same interval. `PERF_FORMAT_GROUP` returns all of
  them in one `read`.
- `PERF_FORMAT_TOTAL_TIME_ENABLED` and `_RUNNING` report multiplexing: if running is less than
  enabled, the counts cover only part of the region and scaling them is an estimate.
- `exclude_kernel = 1` keeps the request within what `perf_event_paranoid` 2 allows.
- `ioctl` enable and disable are system calls. Around a region of a few hundred nanoseconds their
  cost and their effect on the pipeline dominate; use this for regions of microseconds and more, or
  read the counter in user space.
- **Reading in user space**: the event's mmap page has `cap_user_rdpmc` and an index for the
  `rdpmc` instruction, which reads a counter without a system call. The kernel's `topdown.txt`
  shows the pattern for the top-down metrics on Intel Ice Lake and later. On arm64 and riscv this
  access is controlled by the `kernel.perf_user_access` sysctl. Not exercised here.

Libraries over this interface:

- **libpfm4** (4.13.0; maintained by Stephane Eranian's project, mirrored on GitHub) translates
  vendor event names ("MEM_LOAD_RETIRED.L3_MISS") into the encoding for `perf_event_attr`. Its
  README states that it makes no monitoring system calls itself. Google Benchmark uses it for
  `--benchmark_perf_counters`.
- **PAPI** (7.2.0, 2025-09-12; University of Tennessee) is a portable counter API with named
  preset events and components for other sources. Its high-level API was revised in PAPI 6.0:
  regions are bracketed with `PAPI_hl_region_begin("name")` and `PAPI_hl_region_end("name")`; the
  low-level API is `PAPI_library_init`, event sets, `PAPI_start`, `PAPI_read`. Examples that call
  `PAPI_start_counters` are written for the old high-level API, which is not declared in the current
  `papi.h`.
- **nanobench** reads instructions, cycles and branch misses per benchmark on Linux by itself.

Counter values are for comparing two versions of the same region on the same machine. They are not
portable between CPU models, and a count taken with other threads sharing the physical core includes
their interference.

## Sources

- Intel VTune Profiler product page and user guide (analysis types, command-line analysis names):
  https://www.intel.com/content/www/us/en/developer/tools/oneapi/vtune-profiler.html ,
  https://www.intel.com/content/www/us/en/docs/vtune-profiler/user-guide/current/analysis-types.html
- AMD uProf product page (version 6.0 of 2026-11-05, platforms, licence agreement):
  https://www.amd.com/en/developer/uprof.html
- AMD IBS in perf: `tools/perf/Documentation/perf-amd-ibs.txt` (Linux kernel tree)
- Valgrind 3.28 manual: core, Cachegrind, Callgrind, Massif, DHAT chapters: https://valgrind.org/docs/manual/
- heaptrack README and `src/analyze/print/heaptrack_print.cpp`: https://github.com/KDE/heaptrack
- gperftools `docs/cpuprofile.adoc` and README: https://github.com/gperftools/gperftools
- Tracy v0.15.0: `public/tracy/Tracy.hpp`, `public/client/TracyProfiler.cpp`, README, LICENSE:
  https://github.com/wolfpld/tracy
- Perfetto: README, `docs/instrumentation/tracing-sdk.md`, `docs/instrumentation/track-events.md`,
  SDK v59.1 `perfetto.h`: https://github.com/google/perfetto , https://perfetto.dev/docs/
- perf_event_open(2): https://man7.org/linux/man-pages/man2/perf_event_open.2.html ;
  `tools/perf/Documentation/topdown.txt`; kernel sysctl documentation (`perf_user_access`)
- libpfm4 README: https://github.com/wcohen/libpfm4 ; PAPI `src/papi.h` and RELEASENOTES:
  https://github.com/icl-utk-edu/papi
- Google Benchmark `docs/perf_counters.md`
