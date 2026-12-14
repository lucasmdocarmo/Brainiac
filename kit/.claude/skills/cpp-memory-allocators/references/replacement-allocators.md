# Replacement allocators: jemalloc, mimalloc, TCMalloc, rpmalloc

What each general-purpose allocator documents about its design, how it is linked or preloaded, the
settings worth knowing, its current version and maintenance state, and how to compare them without
fooling yourself. Versions and repository states were read from the projects' repositories and
documentation on 2026-11-26 and read again on 2026-11-30. None of the libraries is available on Compiler Explorer, so nothing in this
file was compiled or run; every option and command is quoted from the project's own documentation, listed
at the end.

A replacement allocator changes the average and the contention behaviour of `malloc`. It does not make
allocation safe on a path with a latency bound: each of them still has a refill path, a path that asks
the kernel for memory and a path that gives memory back. Use one for the parts of a service that
allocate freely, and keep the critical path on arenas and pools
(`references/writing-allocators.md`).

## 1. State on 2026-11-30

| Allocator | Repository | Latest release | Maintenance |
|---|---|---|---|
| jemalloc | `github.com/jemalloc/jemalloc` | 5.4.0 (2026-09-17); 5.3.1 (2026-04-13); before that 5.3.0 (2022-05-06) | active again. The repository was archived in June 2025 and its author wrote that upstream development had ended; Meta announced on 2026-03-02 that it was unarchived. Not archived today; last commit 2026-11-30 |
| mimalloc | `github.com/microsoft/mimalloc` | v3.7.1 (2026-11-24), recommended by the project; v2.5.4 and v1.15.4 are called legacy | active; three maintained lines |
| TCMalloc (Google) | `github.com/google/tcmalloc` | none: no releases or tags, built from the head of the repository | active; last commit 2026-11-30 |
| gperftools (contains the older tcmalloc) | `github.com/gperftools/gperftools` | 2.19.3 (2026-11-10) | active |
| rpmalloc | `github.com/mjansson/rpmalloc` | 2.0.1 (2026-07-15) | active; last commit 2026-11-25 |

Three facts that older articles get wrong:

- **jemalloc is maintained again.** Text written between June 2025 and March 2026 says it is dead.
  Release 5.4.0 removed seven thread-cache options (`lg_tcache_nslots_mul`,
  `tcache_nslots_small_min`, `tcache_nslots_small_max`, `tcache_nslots_large`,
  `tcache_gc_delay_bytes`, `lg_tcache_flush_small_div`, `lg_tcache_flush_large_div`); settings for
  them are silently ignored.
- **"tcmalloc" names two different code bases.** `google/tcmalloc` is Google's current
  implementation. gperftools is the 2005 open-source release as the community continued it. They
  differ in design, build and tuning; advice for one does not apply to the other.
- **mimalloc option names changed.** `MIMALLOC_PAGE_RESET`, found in older guides, is not in the
  current documentation; purging is controlled by `MIMALLOC_PURGE_DELAY`.

## 2. What each one documents about its design

**jemalloc** (manual page for 5.4.0):

- Several arenas to reduce lock contention: by default four times the number of CPUs
  (`opt.narenas`). `opt.percpu_arena` (default `disabled`) binds threads to arenas by the CPU they
  run on.
- A per-thread cache (`opt.tcache`, on by default) serves sizes up to `opt.tcache_max`, 32 KiB by
  default, without synchronisation.
- Unused dirty pages are returned to the system gradually: `opt.dirty_decay_ms` defaults to 10
  seconds; `0` purges at once, `-1` never. `opt.muzzy_decay_ms` covers the second stage and is
  disabled by default (decay time 0).
- `opt.background_thread` (off by default) moves purging to threads owned by the allocator. The
  tuning document says this generally improves tail latency for application threads. The manual
  warns that enabling it through the option string can crash or deadlock during initialisation and
  points to the `background_thread` control, set at run time, as the reliable way.
- Statistics and a sampling heap profiler are built in (section 4).

**mimalloc** (README of the v3 line):

- Free lists are sharded per "mimalloc page" (usually 64 KiB on 64-bit systems, one size class
  each), so blocks allocated close in time are close in memory.
- Each page has a separate list for frees from other threads; such a free is a single
  compare-and-swap.
- Empty pages are purged eagerly (after `MIMALLOC_PURGE_DELAY`).
- First-class heaps: a heap can be destroyed at once, which makes it usable as an arena; in v3 a
  heap can be allocated in from any thread.
- A secure build mode adds guard pages and encrypted free lists; the project puts its cost at
  about 10% on its benchmarks.

**TCMalloc** (`docs/overview.md`, `docs/design.md`):

- A front-end cache per logical CPU, using restartable sequences (`rseq`, merged in Linux 4.18).
  Where `rseq` is unavailable it falls back to per-thread caches, the legacy mode that gave the
  allocator its name.
- A middle-end of central free lists and a back-end that manages memory in pages of 8 KiB by
  default (4, 32 and 256 KiB are build options), with a hugepage-aware page heap.
- Sampling heap profiles and statistics through `tcmalloc::MallocExtension`.
- It implements sized `operator delete` and the over-aligned C++17 functions, and it documents that
  it diverges from the standard in places for performance. It gives no ABI stability and does not
  support dynamic loading and unloading.

**gperftools tcmalloc** (`docs/tcmalloc.html`): a per-thread cache with a free list per size class,
central free lists, and a page heap. Its documentation notes that the central free lists and the page
heap are not sharded, in gperftools and in Google's TCMalloc alike, so cache misses scale less well.

**rpmalloc** (README): a heap per thread, size classes up to 2 MiB, larger blocks mapped directly, every
block aligned to 16 bytes. A page is owned by the allocating thread and frees from other threads are
deferred to it, which avoids locks. Public domain or MIT.

## 3. Linking and preloading

Preloading and installing are done by the user; nothing here needs elevated rights unless the library
is installed system-wide.

| Allocator | Link | Preload (no rebuild) | Notes |
|---|---|---|---|
| jemalloc | `-ljemalloc` | `LD_PRELOAD=<path>/libjemalloc.so.2 ./app` | options: `MALLOC_CONF` (section 4). `--with-jemalloc-prefix` at build time renames the API so it does not replace `malloc` |
| mimalloc | CMake: `find_package(mimalloc REQUIRED)`, then `target_link_libraries(app PUBLIC mimalloc)` or `mimalloc-static`; for C++ also include `mimalloc-new-delete.h` in exactly one source file | `LD_PRELOAD=<path>/libmimalloc.so ./app`; macOS `DYLD_INSERT_LIBRARIES` | Windows: link the mimalloc DLL and ship `mimalloc-redirect.dll` next to the executable; check with `MIMALLOC_VERBOSE=1` that the override took effect |
| TCMalloc (Google) | Bazel: `malloc = "@com_google_tcmalloc//tcmalloc"` on the binary rule | not supported as a workflow; the project builds with Bazel and links statically | needs C++17, GCC 12.1 or later or Clang 11 or later, Linux |
| gperftools | `-ltcmalloc`, or `-ltcmalloc_minimal` without the heap profiler and checker | `LD_PRELOAD=<path>/libtcmalloc.so ./app` | |
| rpmalloc | add `rpmalloc.c` to the build; `ENABLE_OVERRIDE=1` (the default) replaces the `malloc` family | `LD_PRELOAD=<path>/librpmalloc.so ./app` (Linux and macOS only) | |

Rules that apply to all of them:

- **One allocator per process.** Memory from one allocator freed by another is heap corruption.
  That happens when a shared library is linked against a different allocator, or when a static
  library carries its own. glibc's manual requires a replacement to provide the complete set of
  functions (`malloc`, `free`, `calloc`, `realloc`, `aligned_alloc`, `memalign`, `posix_memalign`,
  `malloc_usable_size` and the others it lists), and warns that an incomplete set leads to heap
  corruption.
- **Static linking:** the replacement must come before `libc.a` on the link line (glibc manual).
- **`mallopt`, `mallinfo2` and `GLIBC_TUNABLES=glibc.malloc.*` stop working** when another allocator
  is in use: they have no effect or return wrong statistics (glibc manual). Use the replacement's
  own statistics.
- **Sanitizers bring their own allocator.** Do not combine a replacement allocator with ASan, MSan
  or TSan builds.
- **Check that it took effect**: the allocator's own verbose or statistics output, or
  `ldd`/`/proc/<pid>/maps` for the library.

## 4. Settings worth knowing

**jemalloc.** Options are read, in this order, from the string given at build time with
`--with-malloc-conf`, the global variable `malloc_conf`, the name the symbolic link `/etc/malloc.conf`
points to, and the environment variable `MALLOC_CONF`.

```bash
# Run by the user. Examples from the project's TUNING.md.
MALLOC_CONF="background_thread:true,metadata_thp:auto" ./app   # CPU first, with a longer decay time
MALLOC_CONF="narenas:1,tcache_max:1024" ./app                  # small footprint
MALLOC_CONF="stats_print:true" ./app                           # statistics at exit

# Heap profiling: needs a jemalloc built with --enable-prof.
MALLOC_CONF="prof:true,lg_prof_sample:19,prof_final:true" ./app   # writes <prefix>.<pid>.<seq>.f.heap at exit
jeprof --show_bytes ./app jeprof.*.heap
```

- `lg_prof_sample:19` is the default: one sample per 512 KiB of allocation on average.
  `prof_leak:true` reports leaks at exit and works only together with `prof_final:true`.
  `prof_active:false` starts with profiling loaded but idle; the `prof.active` control turns it on
  in a running process, and the `prof.dump` control writes a profile on demand.
- Statistics from inside the process: write to the `epoch` control to refresh, then read
  `stats.allocated` (bytes the application holds), `stats.active` (bytes in pages with live
  allocations), `stats.resident` (bytes of physically resident pages mapped by the allocator) and
  `stats.retained`. `malloc_stats_print()` prints everything; `"J"` in its options gives JSON.
- `opt.thp` (`always`, `never`, `default`) controls `MADV_HUGEPAGE` on the allocator's mappings;
  `opt.metadata_thp` does the same for its metadata.

**mimalloc.** Environment variables, or `mi_option_set` in code.

| Variable | Effect |
|---|---|
| `MIMALLOC_SHOW_STATS=1` | statistics at exit (detailed in a debug build) |
| `MIMALLOC_VERBOSE=1` | verbose messages, including whether large pages and the override are active |
| `MIMALLOC_PURGE_DELAY=N` | milliseconds before unused memory is purged; 1000 by default in v3 |
| `MIMALLOC_ARENA_EAGER_COMMIT=2` | commit the large arenas (usually 1 GiB) eagerly |
| `MIMALLOC_ALLOW_THP=0` | disable transparent huge pages for the process |
| `MIMALLOC_ALLOW_LARGE_OS_PAGES=1` | use 2 or 4 MiB OS pages where available |
| `MIMALLOC_RESERVE_HUGE_OS_PAGES=N` | reserve `N` 1 GiB pages at start-up; the project recommends this over the previous option |
| `MIMALLOC_USE_NUMA_NODES=N` | assume at most `N` NUMA nodes |

**TCMalloc (Google).** Tuning is through build configuration and `tcmalloc::MallocExtension`
(`docs/tuning.md`): the logical page size (8 KiB default; 32 KiB and 256 KiB variants trade memory
for speed), the per-CPU cache limit (`tcmalloc_max_per_cpu_cache_size`), and memory release, either
`MallocExtension::ReleaseMemoryToSystem` or a background thread running
`MallocExtension::ProcessBackgroundActions`.

**gperftools.** Environment variables: `TCMALLOC_RELEASE_RATE` (default 1.0; 0 never returns memory;
the documentation calls 0 to 10 reasonable), `TCMALLOC_MAX_TOTAL_THREAD_CACHE_BYTES` (the page lists
the default as 33554432 and describes it as 16 MB in the same entry: read the value from the version
you run), `TCMALLOC_AGGRESSIVE_DECOMMIT`, `TCMALLOC_SAMPLE_PARAMETER`. `HEAPPROFILE=<file prefix>`
turns on its heap profiler.

**rpmalloc.** Compile-time defines: `ENABLE_STATISTICS`, `ENABLE_ASSERTS`, `ENABLE_VALIDATE_ARGS`,
`ENABLE_THP`, `ENABLE_OVERRIDE`. Huge pages and a custom memory-mapping interface are passed to
`rpmalloc_initialize_config`. A thread that goes idle can release what its heap holds with
`rpmalloc_thread_collect_unused`.

**glibc malloc** (when you stay with the default):

```bash
# Run by the user. Tunables are colon-separated name=value pairs.
GLIBC_TUNABLES=glibc.malloc.arena_max=4:glibc.malloc.trim_threshold=268435456 ./app
GLIBC_TUNABLES=glibc.malloc.hugetlb=1 ./app     # madvise(MADV_HUGEPAGE) on malloc's mmap regions
```

`arena_max` bounds the number of arenas; fewer arenas use less memory and contend more. When it is
not set, the limit is eight times the number of online cores on 64-bit systems up to glibc 2.43
(`NARENAS_FROM_NCORES` in `malloc/arena.c`); glibc 2.44 changed it to the number of online cores,
and at least `arena_test` (8 on 64-bit systems), which is what the current manual describes. Setting `mmap_threshold` fixes the threshold and turns its dynamic adjustment
off. `hugetlb=2` makes malloc use `MAP_HUGETLB` directly.

## 5. Comparing allocators honestly

Published charts, including each project's own, show the workloads their authors chose. rpmalloc's
README says of its own chart that the numbers are not to be read as absolute performance figures.
Decide with your service.

1. **Use the real workload**: the production binary, production flags, a replay or load generator
   with production traffic shape, the production thread count and the production machine type. A
   loop of `malloc`/`free` of one size measures the fast path every allocator is good at.
2. **Fix the environment and write it down**: kernel, transparent huge page mode
   (`/sys/kernel/mm/transparent_hugepage/enabled`), NUMA policy, CPU pinning, allocator version and
   every option. Allocators react differently to THP: compare them under the mode production uses.
3. **Measure three things together.** Latency as a distribution: p50, p99, p99.9, p99.99 and the
   maximum, recorded with a histogram that corrects for coordinated omission (HdrHistogram does).
   Throughput at a fixed latency target. Memory: resident set size at steady state and at peak
   (`/usr/bin/time -v` prints the maximum; the second field of `/proc/<pid>/statm`, in pages, gives it live). A faster
   allocator that holds twice the memory is a different trade, not a win.
4. **Run long enough.** Fragmentation and the decay or purge behaviour appear after hours of mixed
   allocation, not in a 30-second run. See `references/review-checklist.md`.
5. **Repeat and compare distributions**, with the runs interleaved (A, B, A, B) so that drift in the
   machine does not look like a difference between allocators.
6. **Look at the slow paths**: `perf stat -e page-faults` and
   `strace -f -c -e trace=%memory` for each candidate show how often it goes to the kernel under
   your load, which is what makes the tail.
7. **Preloading is enough to rank candidates**; link the winner properly before shipping, and test
   every shared library and plugin with it.

## Sources

Retrieved 2026-11-26.

- jemalloc: `https://jemalloc.net/jemalloc.3.html` (manual page, version 5.4.0); repository
  `https://github.com/jemalloc/jemalloc` (`ChangeLog`, `TUNING.md`, `INSTALL.md`, releases feed,
  commit feed, archived flag of the repository page);
  `https://jasone.github.io/2025/06/12/jemalloc-postmortem/`;
  `https://engineering.fb.com/2026/03/02/data-infrastructure/investing-in-infrastructure-metas-renewed-commitment-to-jemalloc/`.
- mimalloc: `https://github.com/microsoft/mimalloc` (`readme.md` on the `dev3` branch, releases
  feed).
- TCMalloc: `https://github.com/google/tcmalloc` (`docs/overview.md`, `docs/design.md`,
  `docs/tuning.md`, `docs/quickstart.md`, `docs/platforms.md`, `docs/compatibility.md`,
  `docs/gperftools.md`).
- gperftools: `https://gperftools.github.io/gperftools/tcmalloc.html`,
  `https://gperftools.github.io/gperftools/heapprofile.html`, releases feed of
  `https://github.com/gperftools/gperftools`.
- rpmalloc: `https://github.com/mjansson/rpmalloc` (`README.md`, releases feed).
- glibc manual: `https://sourceware.org/glibc/manual/latest/html_node/Replacing-malloc.html`,
  `Tunables.html`, `Memory-Allocation-Tunables.html`.
