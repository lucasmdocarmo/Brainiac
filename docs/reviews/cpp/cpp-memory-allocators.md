# Log: cpp-memory-allocators (new skill)

Written 2026-11-26. Files: `kit/.claude/skills/cpp-memory-allocators/SKILL.md`, `NOTICE.md` and seven
files under `references/`. This log records the sources fetched per file, what was compiled and where,
what could not be compiled, errors found in the inputs, and what is left open.

## 1. How it was checked

- Pages were fetched with `curl` and read as text: cppreference, the working draft (eel.is), man7.org,
  docs.kernel.org, the glibc manual, learn.microsoft.com, gcc.gnu.org, clang.llvm.org, jemalloc.net,
  and raw files and release feeds of the allocator and tool repositories on GitHub.
- Examples were compiled and run through the Compiler Explorer API on six configurations:

  | Name | Compiler | Flags |
  |---|---|---|
  | gcc | GCC 16.2 (libstdc++ 16) | `-std=c++NN -Wall -Wextra -Wpedantic -Werror -pthread -O2` |
  | clang | Clang 23.1 (libstdc++ 15) | the same |
  | libcxx | Clang 23.1 (libc++ 23) | the same, `-stdlib=libc++` |
  | msvc | MSVC 19.51 | `/std:c++NN` (`c++latest` for C++23) `/W4 /WX /permissive- /EHsc /O2` |
  | gccsan | GCC 16.2 | `-O1 -g -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer` |
  | clangsan | Clang 23.1 | the same |

  Compiler Explorer executes MSVC builds too, so every program was run on all four non-sanitizer
  configurations. Assertions are active in all runs (no `NDEBUG`).
- The published blocks were extracted from the finished markdown files and compiled again, so what is
  in the kit is what was compiled.

## 2. Examples: 17 programs

| File | Block | Standard | gcc, clang, libcxx | msvc | gccsan, clangsan |
|---|---|---|---|---|---|
| allocation-cost-and-detection.md | counting `operator new` and probe | C++17 | compiled, ran | compiled, ran | compiled, ran |
| pmr-and-allocator-model.md | minimal allocator, `allocate_shared` | C++17 | compiled, ran | compiled, ran | compiled, ran |
| pmr-and-allocator-model.md | request arena, pool, null default resource | C++20 | compiled, ran | compiled, ran | compiled, ran |
| pmr-and-allocator-model.md | `allocate_at_least` | C++23 | compiled, ran (clang with libstdc++ 15 builds the fallback `main`: no feature macro) | compiled, ran | compiled, ran |
| writing-allocators.md | arena with markers | C++17 | compiled, ran | compiled, ran | compiled, ran |
| writing-allocators.md | fixed-size pool | C++20 | compiled, ran | compiled, ran | compiled, ran |
| writing-allocators.md | slab `memory_resource` | C++20 | compiled, ran | compiled, ran | compiled, ran |
| writing-allocators.md | alignment | C++17 | compiled, ran | compiled, ran | compiled, ran |
| writing-allocators.md | lifetime | C++23 | compiled, ran (`start_lifetime_as` part active on gcc only) | compiled, ran (part active) | compiled, ran |
| writing-allocators.md | sized deallocation | C++17 | compiled, ran | compiled, ran | compiled, ran |
| os-memory.md | mapped region | C++17 | compiled, ran | compiled, ran (Windows branch) | compiled, ran |
| os-memory.md | `mbind` | C++17 | compiled, ran (`mbind` to node 0 succeeded) | fallback `main` only | compiled, ran |
| os-memory.md | libnuma | C++17 | **fallback only**: no `<numa.h>` on Compiler Explorer | fallback only | fallback only |
| zero-copy-and-layout.md | parsing with views | C++20 | compiled, ran | compiled, ran | compiled, ran |
| zero-copy-and-layout.md | layout | C++20 | compiled, ran | compiled, ran | compiled, ran |
| zero-copy-and-layout.md | `writev`, `mmap`, `sendfile` | C++20 | compiled, ran | fallback `main` only | compiled, ran |
| review-checklist.md | fragmentation experiment | C++17 | compiled, ran | fallback `main` only | compiled; **assertions fail by design** under ASan, which replaces `malloc` |

Additional runs that are not published as examples:

- A variant of the arena that reads through a pointer kept across `rewind`: ASan reports
  "use-after-poison" on GCC 16.2 and Clang 23.1. This backs the poisoning claim.
- A probe of feature-test macros and sizes (results in section 4).
- `monotonic_buffer_resource::release` followed by an allocation, on the three libraries (section 4).
- `std::is_nothrow_move_constructible` for `std::list<int>` and `std::map<int,int>`: true on libstdc++
  and libc++, false on MSVC 19.51.

Not compiled:

- The libnuma branch of the NUMA example (no libnuma on Compiler Explorer). Each call was checked
  against `numa(3)`.
- Anything involving jemalloc, mimalloc, TCMalloc, gperftools or rpmalloc: none is in Compiler
  Explorer's library list. `replacement-allocators.md` contains no C++ code; its shell lines are
  quoted from the projects' documentation.
- Windows large pages (`MEM_LARGE_PAGES`) and `VirtualAllocExNuma`: described from Microsoft's
  documentation only.
- Shell commands (perf, heaptrack, ltrace, strace, numactl, valgrind) were not executed; options were
  checked against the man pages or the tool's source.

## 3. Sources fetched, per file

Each reference file ends with its own list; this is the summary.

- **allocation-cost-and-detection.md**: glibc manual (GNU allocator, tunables, malloc parameters,
  probes, replacing malloc); `mallopt(3)`, `mmap(2)`, `getrusage(2)`, `perf-probe(1)`, `perf-stat(1)`,
  `perf-record(1)`, `ltrace(1)`, `strace(1)`; kernel `hugetlbpage`; sources of libstdc++
  (`basic_string.h`, `std_function.h`, `any`), libc++ (`string`, `any`, `__functional/function.h`) and
  microsoft/STL (`xstring`, `functional`, `any`); libstdc++ dual ABI; Itanium C++ ABI exception
  handling; draft `replacement.functions`, `new.delete.single`; heaptrack README and
  `heaptrack_print.cpp`; Valgrind Massif and DHAT manuals; Clang ASan and LSan pages; GCC
  instrumentation options; Microsoft conformance table.
- **pmr-and-allocator-model.md**: cppreference pages for `Allocator`, `allocator_traits`,
  `allocation_result`, `allocate_at_least`, `allocate_shared`, `make_shared`,
  `scoped_allocator_adaptor`, `uses_allocator`, `memory_resource` and members,
  `polymorphic_allocator` and members, the three resource classes and their members, `pool_options`,
  `set_default_resource`, compiler support for C++17 and C++23; draft sections on allocator
  requirements and `mem.res.*`; microsoft/STL `memory_resource`.
- **writing-allocators.md**: cppreference `align`, `aligned_alloc`, `operator new`, `operator delete`,
  `align_val_t`, `alignas`, `launder`, `construct_at`, `destroy_at`, `start_lifetime_as`,
  `ImplicitLifetimeType`, `is_implicit_lifetime`, `lifetime`, `object`, `bit_cast`, compiler support
  for C++17, C++20 and C++23; draft `intro.object`, `basic.life`, `basic.types.general`, `expr.add`,
  `new.delete.single`, `ptr.launder`, `basic.compound`; GCC C++ dialect options; Clang 19 release
  notes; Microsoft `_aligned_malloc`; `posix_memalign(3)`.
- **replacement-allocators.md**: jemalloc manual page (5.4.0), `ChangeLog`, `TUNING.md`, `INSTALL.md`,
  repository page and feeds, the author's post of 2025-06-12 and Meta's post of 2026-03-02; mimalloc
  `readme.md` (branch `dev3`) and release feed; TCMalloc `docs/*.md`; gperftools documentation and
  feed; rpmalloc README and feed; glibc manual.
- **os-memory.md**: `mmap(2)`, `madvise(2)`, `mlock(2)`, `mbind(2)`, `set_mempolicy(2)`, `numa(3)`,
  `numa(7)`, `numactl(8)`, `numastat(8)`, `proc_pid_smaps(5)`; kernel `hugetlbpage`, `transhuge`,
  `numa_memory_policy`; Microsoft `VirtualAlloc`, large-page support, `VirtualLock`,
  `VirtualAllocExNuma`.
- **zero-copy-and-layout.md**: cppreference `span`, `basic_string_view`, `bit_cast`,
  `no_unique_address`, `ebo`, `object`, compiler support; `readv(2)`, `sendfile(2)`, `splice(2)`,
  `vmsplice(2)`, `mmap(2)`, `madvise(2)`.
- **review-checklist.md**: `mallinfo(3)`, `malloc_trim(3)`, `malloc_info(3)`, `mallopt(3)`; glibc
  manual; jemalloc manual page; heaptrack; LSan; Massif.

## 4. Measurements made for the skill

All on Compiler Explorer hosts, x86-64, 2026-11-26. They are stated in the text as measurements.

| Quantity | libstdc++ 16 (GCC 16.2) | libstdc++ 15 (Clang 23.1) | libc++ 23 | MSVC 19.51 |
|---|---|---|---|---|
| `sizeof(std::string)` / small capacity | 32 / 15 | 32 / 15 | 24 / 22 | 32 / 15 |
| `std::function`: capture bytes at which `operator new` is first called (trivially copyable capture) | 24 | 24 | 32 | 56 |
| `std::any`: 16-byte / 24-byte / 64-byte value allocates | yes / yes / yes | yes / yes / yes | no / no / yes | no / no / yes |
| 1000 `push_back` into `vector<int>` | 11 | 11 | 11 | 18 |
| 100 insertions: `list` / `map` / `unordered_map` | 100 / 100 / 104 | 100 / 100 / 104 | 100 / 100 / 107 | 101 / 101 / 104 |
| `ostringstream`, short text | 0 | 0 | 0 | 1 |
| `sizeof(pmr::vector<int>)` / `sizeof(vector<int>)` | 32 / 24 | 32 / 24 | 32 / 24 | 32 / 24 |
| `sizeof(pmr::string)` | 40 | 40 | 32 | 40 |
| pool `options()` default `largest_required_pool_block` | 4096 | 4096 | 1048576 | reports a very large value; not quoted in the skill |
| `release()` rewinds the initial buffer | yes | not run | yes | **no** |
| `__cpp_lib_start_lifetime_as` | 202207 | absent | absent | 202207 |
| `__cpp_lib_is_implicit_lifetime` | 202302 | absent | 202302 | 202302 |
| `__cpp_lib_allocate_at_least` | 202302 | absent | 202302 | 202302 |
| `hardware_destructive_interference_size` | 64 | 64 | 64 | 64 |
| `__STDCPP_DEFAULT_NEW_ALIGNMENT__` / `alignof(max_align_t)` | 16 / 16 | 16 / 16 | 16 / 16 | 16 / 8 |
| `sizeof` of `{ [[no_unique_address]] Empty e; int x; }` | 4 | 4 | 4 | 8 |

Other observations: the 16 MiB region in `os-memory.md` took 8 page faults on first touch (520 under
ASan) and none on the second pass; the fragmentation experiment's output is reproduced in
`review-checklist.md`.

## 5. Findings worth the maintainer's attention

1. **MSVC's `monotonic_buffer_resource::release()` does not rewind the initial buffer** when nothing
   was taken from upstream (source `stl/inc/memory_resource`, and the run on 19.51). LWG 3120 requires
   it; libstdc++ 16 and libc++ 23 do it. The first draft of the PMR example relied on `release()` and
   failed on MSVC only. The skill now constructs one resource per request and says why.
   `.claude/skills/cpp-stl/references/allocators-and-pmr.md` mentions `release()` without this caveat;
   it is not wrong, but a cross-reference there would help. That file was not edited (out of scope).
2. **libstdc++ stores a `std::function` target inline only if it is trivially copyable** and at most
   two pointers in size. A lambda capturing a `std::string` or a `shared_ptr` allocates there
   regardless of size.
3. **MSVC's `std::list` and `std::map` allocate a sentinel on construction and are not nothrow move
   constructible.**
4. **jemalloc is maintained again** (unarchived March 2026; releases 5.3.1 and 5.4.0 in 2026), and
   5.4.0 removed seven thread-cache options.
5. **The glibc manual of the current release** gives a default `tcache_count` of 16 and says the
   fastbins have been removed; older descriptions of glibc malloc no longer match.
6. **`MAP_HUGE_2MB` needs `<linux/mman.h>`** on the glibc of the Compiler Explorer images; including
   only `<sys/mman.h>` did not compile.

## 6. Errors and unsupported claims found in the inputs

Skill pack:

| Where | What it says | What the primary source says |
|---|---|---|
| `profilers/heaptrack` | `heaptrack_print -p 10` shows the top 10 hotspots | `-p` is `--print-peaks`, a switch; the count is `-n` (`--peak-limit`) |
| `profilers/heaptrack` | `heaptrack_print -f file > alloc.folded` gives flame graph data | `-f` is `--file`; collapsed stacks are `-F <file>` (`--print-flamegraph`) |
| `profilers/heaptrack` | `--min-cost` filters by size; `-s` is a short summary | no `--min-cost` option exists; `-s` is `--sub-peak-limit` |
| `profilers/heaptrack` | compare runs by `diff` of two text reports | `heaptrack_print --diff <file>` exists |
| `profilers/heaptrack` | output file `heaptrack.<prog>.<pid>.zst` | the name and compression depend on the build; the README examples show `/tmp/heaptrack.APP.PID.gz`. heaptrack prints the name |
| `profilers/heaptrack` | overhead "~2-3x" against "~20x" for Massif | no such figures in either tool's documentation; not repeated |
| `allocators/custom-allocators` | `MIMALLOC_PAGE_RESET=1` | not in the current mimalloc documentation; purging is `MIMALLOC_PURGE_DELAY` |
| `allocators/custom-allocators` | build mimalloc and run `./mimalloc-bench` | mimalloc-bench is a separate repository, not a binary of the mimalloc build |
| `allocators/custom-allocators` | `MALLOC_CONF="background_thread:true,..."` as the way to enable background threads | the jemalloc manual warns that enabling it through the option can crash or deadlock during initialisation and points to the run-time control |
| `allocators/custom-allocators` | `aligned_alloc(64, block_size * num_blocks)` | the size must be a multiple of the alignment; the product need not be |
| `allocators/custom-allocators` | arena check `a->offset + padding + size > a->capacity` on integer-rounded pointers | can overflow; the skill uses `std::align` |
| `allocators/custom-allocators` | "mimalloc generally lower metadata overhead than jemalloc" | not sourced; not repeated |
| `allocators/custom-allocators` | `LD_PRELOAD=libtcmalloc.so.4` under "tcmalloc" with no distinction | that is gperftools; Google's TCMalloc is a different code base built with Bazel |
| `allocators/numa-programming` | "Expect 1.5-3x slowdown for remote access" | not sourced; not repeated |
| `allocators/numa-programming` | `mbind` shown with the libnuma header only | glibc has no wrapper; stated in the skill |
| `low-level-programming/cpu-cache-opt` | a table of cache sizes and latencies in cycles, and miss-rate thresholds ("> 5% is concerning") | no source given; not carried over. Cache material is left to the existing low-latency skill |
| `low-level-programming/memory-model` | atomics and memory ordering | out of this skill's scope; nothing taken |

Books:

| Where | What it says | Assessment |
|---|---|---|
| C++ Memory Pool Allocator | each `new` has "system call overhead" | wrong as a general statement: glibc serves most requests from user-space caches and arenas; a system call happens when the heap grows or for large blocks |
| C++ Memory Pool Allocator | `malloc` about 100-500 ns, pool 5-20 ns, "10-50x faster", "15x" from one benchmark | no hardware, allocator or method given; not repeated |
| C++ Memory Pool Allocator | padding example `struct alignas(64) Counter { std::atomic<int> value; char padding[60]; }` | the padding array is redundant: `alignas(64)` already rounds the size to 64 |
| C++ Memory Pool Allocator | thread-local pools give "perfect scalability" and are "NUMA-friendly" | omits the cross-thread free problem and that NUMA placement depends on first touch |
| C++ Memory Pool Allocator | double-free check by walking the free list | linear in the free list; the skill recommends ASan poisoning |

The other five books were used only through their tables of contents (see `NOTICE.md`); no statement of
theirs was checked or carried over, so no errors are reported for them.

## 7. Left open

- **Not verified by running:** every shell command; the libnuma calls; the Windows large-page and NUMA
  calls; all allocator settings. They are quoted from documentation and marked as such in the files.
- **Could not be fetched:** the glibc wiki page `MallocInternals` (the site answered with a bot check).
  The glibc manual was used instead, and the skill says less about glibc's internals as a result.
- **gperftools documentation is self-inconsistent** on the default of
  `TCMALLOC_MAX_TOTAL_THREAD_CACHE_BYTES` (33554432 in the table, "16MB" in the text). The skill reports
  both and gives no value.
- **Not covered:** macOS; `MSG_ZEROCOPY`, `io_uring` and kernel bypass (networking material); lock-free
  free lists and ABA (concurrency material); whether each library's containers call
  `allocate_at_least`.
- **For the coordinator:** add the skill to the root files (`README.md`, `CHANGELOG.md`,
  `docs/roadmap.md`, version files) and, if the notices file lists per-skill inputs, the six books and
  the skill pack named in the skill's `NOTICE.md`. `bash eng/check-kit.sh` passes with the skill in
  place (11 skills).

## Addendum (2026-11-30)

`allocation-cost-and-detection.md`, section 3: added that allocation counts depend on the optimisation
level. The working draft's [expr.new]/14 lets an implementation omit a call to a replaceable global
allocation function (read on eel.is, 2026-11-30); the `cpp-design-architecture` review measured 2, 0 and
1 calls for the same copy on GCC 16.2 at `-O0`, `-O1` and `-O2`. The text now says to build the counting
test with production flags, to assert the promise rather than an exact count, and to re-measure the
counts quoted in the file.

## Final revision (2026-11-30)

A second, independent review of every file, start to end: allocation claims re-checked against the
draft, the man pages, glibc's manual and source, and each allocator's repository; every example
compiled and run again, under ASan and UBSan, and on MSVC.

### Changes, with the source that settles each

| File | Was | Now | Source |
|---|---|---|---|
| `references/zero-copy-and-layout.md`, system-call program | `assert(pipe(channel) == 0)`, `assert(write(...) == ...)`, `assert(read(...) == sent)`, `assert(munmap(...) == 0)`: with `NDEBUG` the calls themselves were compiled out and the program went on with an invalid descriptor | a `require(bool, const char*)` helper checks every system call (prints with `perror`, exits); `assert` is kept for value checks; `close` results checked | `.claude/rules/error-handling.md` ("An `assert` is for a bug ... compiled out when `NDEBUG` is defined"); the block now compiles and runs with `-DNDEBUG` |
| `references/writing-allocators.md`, section 5 | `std::aligned_alloc`: "the size must be a multiple of the alignment, and the call fails otherwise" | C11 as corrected by DR 460 says the call fails with a null pointer; glibc 2.39 returned a block for `aligned_alloc(64, 100)` all the same; round the size up and rely on neither | cppreference `aligned_alloc` (C and C++ pages); run on Compiler Explorer at `-O0 -fno-builtin` (at `-O2` GCC can elide the call, so a test there proves nothing) |
| `SKILL.md`, common mistakes | `std::aligned_alloc(64, 100)`: "the call fails" | the C standard says it fails, glibc 2.39 returns a block: the result depends on the C library | as above |
| `references/writing-allocators.md`, section 5 | over-aligned `new` before C++17: "the alignment was silently ignored" | the new-expression did not pass the alignment, and GCC 16.2 warns in C++14 mode with `-Waligned-new` (part of `-Wall`) | GCC 16.2 output for an `alignas(64)` type at `-std=c++14 -Wall` |
| `references/writing-allocators.md`, section 7 | "A program that replaces the unsized global `operator delete` must replace the sized one consistently" | replacing the sized form *shall* bring the unsized one; replacing the unsized form *should* bring the sized one, whose default forwards to the unsized form today and, the draft warns, might not in the future | eel.is [new.delete.single] (Remarks, Default behavior) |
| `references/writing-allocators.md`, section 3 | the cast-to-`FreeSlot*` shortcut "is only defined because a pointer is an implicit-lifetime type and the storage came from an allocation function" | defined only in storage fresh from an allocation function; once a `T` has lived in the slot, destroying it creates nothing, and the shortcut writes through a pointer to no object | [intro.object] (operations that create objects implicitly); [basic.life] |
| `references/writing-allocators.md`, pool | `::operator new(slot_bytes * capacity, ...)` with no overflow check | `allocate_slots` throws `std::bad_array_new_length` when the product would wrap | `.claude/rules/security.md` ("Check before you compute") |
| `references/writing-allocators.md`, pool test | `assert(pool.create(...) == nullptr)`: the call vanishes under `NDEBUG` | the call is made outside the assert | `.claude/rules/error-handling.md` |
| `references/writing-allocators.md`, lifetime program; `references/review-checklist.md`, fragmentation program | `assert(raw != nullptr)` / `assert(pointer != nullptr)` after `malloc`, followed by a write | an `if` that returns 1: allocation failure is a run-time condition, not a bug | `.claude/rules/error-handling.md` |
| `references/replacement-allocators.md`, glibc | `arena_max` "default: the number of online cores" | up to glibc 2.43 the limit is eight times the online cores on 64-bit systems (`NARENAS_FROM_NCORES`); glibc 2.44 changed it to the number of online cores, at least `arena_test` (8 on 64-bit), which is what the current manual describes | `malloc/arena.c` at tags `glibc-2.39`, `glibc-2.42`, `glibc-2.43`, `glibc-2.44` (sourceware.org git); glibc manual, "Memory Allocation Tunables" |
| `references/replacement-allocators.md`, state table | dated 2026-11-26; jemalloc last commit 2026-11-23, TCMalloc 2026-11-26 | dated 2026-11-30; both last commits 2026-11-30 | GitHub API and Atom feeds |
| `references/os-memory.md`, limits | `RLIMIT_MEMLOCK` and `CAP_IPC_LOCK` only | adds that without `CAP_IPC_LOCK`, `mlockall(MCL_CURRENT)` compares the whole virtual size (`total_vm`) with the limit, so it can fail where `mlock` of one region succeeds | `mm/mlock.c` (`SYSCALL_DEFINE1(mlockall)`), master, 2026-11-30; FACTS.md |
| `references/allocation-cost-and-detection.md`, table | MSVC `std::any`: "at least 24 bytes" | 56 bytes for a trivially copyable value, 48 otherwise (also needs a `noexcept` move and at most `max_align_t` alignment), with a note giving the source | microsoft/STL `stl/inc/any` (`_Any_trivial_space_size`, `_Any_small_space_size`, `_Any_is_trivial`, `_Any_is_small`); a counting `operator new` run on MSVC 19.51: 0 calls up to 56 bytes trivially copyable and up to 48 bytes otherwise, 1 call above |
| `SKILL.md`, related skills | skills named without paths | in-repo paths, plus `cpp-lock-free-concurrency` (lock-free free lists, ABA and reclamation, which section 7 listed as "not covered") and `cpp-computer-architecture` | the files exist (`eng/check-kit.sh`) |

### Re-verified and found correct (no change)

glibc manual: `tcache_max` 1032 bytes (default and maximum) and `tcache_count` 16, `arena_test` 2/8,
`hugetlb=1` and `=2`; `mallopt(3)`; `malloc_trim(3)` since glibc 2.8; `mmap(2)` flags and the Linux
version of each (`MAP_POPULATE` 2.5.46, `MAP_LOCKED` 2.5.37 and its weaker semantics, `MAP_HUGETLB`
2.6.32, `MAP_HUGE_2MB` 3.8, `MAP_FIXED_NOREPLACE` 4.17); `madvise(2)` (`MADV_HUGEPAGE` 2.6.38,
`MADV_POPULATE_WRITE` 5.14 and that it reports failure where `MAP_POPULATE` does not,
`MADV_COLLAPSE` 6.1, `MADV_FREE` 4.5, `MADV_DONTDUMP` 3.4); cppreference C++23 support table
(`allocate_at_least`: libstdc++ 16, libc++ 15, MSVC 19.30; `start_lifetime_as`: libstdc++ 16 and
MSVC 19.51; `is_implicit_lifetime`: libstdc++ 16, libc++ 20, MSVC 19.51); jemalloc 5.4.0
(2026-09-17) and 5.3.1 (2026-04-13), not archived; mimalloc v3.7.1, v2.5.4 and v1.15.4
(2026-11-24) and the v3 options and defaults quoted (`MIMALLOC_PURGE_DELAY` 1000 ms in v3, pages
usually 64 KiB, secure mode about 10%); gperftools 2.19.3 (2026-11-10); rpmalloc 2.0.1
(2026-07-15, last commit 2026-11-25); Google's TCMalloc has no releases. The PMR, allocator-model,
lifetime and pointer rules were re-read against the draft and stand as written.

### Compiled and run (2026-11-30)

All 17 blocks, extracted from the published files:

- GCC 16.2, Clang 23.1 (libstdc++ 15), Clang 23.1 with libc++ 23, and MSVC 19.51 (Compiler
  Explorer now executes MSVC programs): all compile without diagnostics and exit 0; the
  Linux-only programs build their fallback on MSVC.
- ASan and UBSan (`-O1 -g -fsanitize=address,undefined -fno-sanitize-recover=all`) on GCC 16.2
  and Clang 23.1: every block except the fragmentation program (excluded by design, as its file
  says) runs clean.
- The mapped-region program printed again 8 faults on the first touch of 16 MiB and 0 on the
  second (520 under ASan), and on MSVC `locked: 0`, as the text says.
- The counting program's full output on libstdc++ 16, libc++ 23 and MSVC 19.51 matches every row of
  the table in `allocation-cost-and-detection.md` section 2 (string sizes 32/24/32 and 15/22/15,
  `std::function` in place up to 16/24/48 bytes, `std::any` 8/24 bytes and the MSVC figures above,
  1000 `push_back` 11/11/18, list and map 100/100/101, `unordered_map` 104/107/104,
  `ostringstream` 0/0/1).
- With `-DNDEBUG`: the system-call program and the pool program compile and run; the other
  programs use some variables only inside `assert` and are meant to be built with assertions on, as
  section 1 states.

### Left open

Nothing stated as fact is unconfirmed. The open items of section 7 stand as written there (macOS,
`MSG_ZEROCOPY` and kernel bypass belong to other skills; the gperftools page's two defaults are
reported as the page gives them).
