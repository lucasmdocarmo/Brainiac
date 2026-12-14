---
name: cpp-memory-allocators
description: Memory allocation for latency-critical C++ - why malloc and operator new do not belong on a hot path, which standard library operations allocate without saying so (measured per library) and the tools that prove it (a counting operator new, heaptrack, perf probes, sanitizers, allocator profiling), std::pmr in depth and the C++11 allocator model with allocator_traits, allocate_shared and C++23 allocate_at_least, writing arena, stack, pool and slab allocators correctly (alignment, object lifetime, std::launder, implicit-lifetime types, start_lifetime_as, pointer rules, sized deallocation), the replacement allocators jemalloc, mimalloc, TCMalloc and rpmalloc with their current state and settings, operating-system memory (mmap, huge pages, transparent huge pages, pre-faulting, mlock, NUMA, the Windows equivalents), zero-copy views and data layout, and a review checklist that separates leaks from retention and fragmentation. Use when designing or reviewing an allocation strategy, removing allocations from a hot path, writing or testing a custom allocator or memory resource, choosing or tuning a malloc replacement, setting up huge pages or NUMA placement, or investigating memory that grows.
---

# Memory allocation and custom allocators for low-latency C++

This skill is for the design, implementation, testing and justification of how a latency-critical
program gets its memory. Its position is simple and each reference file gives the evidence: a path with
a latency bound does not allocate; it uses memory that was obtained, placed, pre-faulted and carved
before the path started. Everything else in the program may use a general-purpose allocator, chosen by
measurement.

Every statement was checked against primary sources on 2026-11-26, and the riskiest again on
2026-11-30 (cppreference, the working draft, the Linux man pages and kernel documentation, glibc's
manual and source, each allocator's own documentation and repository, library sources); each
reference file lists its sources. Seventeen example programs are
complete and were compiled without warnings on GCC 16.2 (libstdc++ 16), Clang 23.1 (with libstdc++ 15
and with libc++ 23) and MSVC 19.51, and run; on GCC and Clang they were run again under ASan and UBSan (one program
measures glibc's allocator and is excluded from the sanitizer run; its file says so).
What could not be compiled or run is marked next to it. Numbers in tables are either quoted from a
named source or were measured by a program in this skill, and say which.

Find the standard the target builds with first (`.claude/skills/cpp-standards/SKILL.md`). A tag such
as (C++20) means the feature does not exist below that standard.

## Reference files

| File | Read it for |
|---|---|
| `references/allocation-cost-and-detection.md` | what an allocation costs and why the cost is unbounded; the measured table of hidden allocations per standard library (small-string sizes, `std::function`, `std::any`, `shared_ptr`, containers, exceptions, streams); the counting `operator new`; heaptrack, `perf` probes, `ltrace`, `strace`, sanitizers, Massif, DHAT |
| `references/pmr-and-allocator-model.md` | the C++11 allocator model and `allocator_traits`, propagation traits, `allocate_shared`; `memory_resource`, `polymorphic_allocator`, the monotonic and pool resources, chaining, the default resource; `allocate_at_least` (C++23); differences between libstdc++, libc++ and MSVC that were found by running code |
| `references/writing-allocators.md` | complete arena (with markers and ASan poisoning), fixed-size pool, slab `memory_resource`; alignment (`alignas`, aligned `operator new`, `std::aligned_alloc`, `std::align`); object lifetime, `std::launder`, implicit-lifetime types, `std::start_lifetime_as`; pointer rules; sized deallocation; how to test an allocator |
| `references/replacement-allocators.md` | jemalloc, mimalloc, TCMalloc (Google's and gperftools'), rpmalloc: documented design, linking and preloading, settings, versions and maintenance state on 2026-11-30; glibc tunables; how to compare allocators honestly |
| `references/os-memory.md` | `mmap` flags, explicit and transparent huge pages, pre-faulting, `mlock`, NUMA policy with `numactl`, `mbind` and libnuma, the Windows equivalents; the start-up sequence for critical memory |
| `references/zero-copy-and-layout.md` | `span`, `string_view`, `bit_cast`, parsing in place; padding, hot and cold fields, AoS and SoA, `[[no_unique_address]]`, false sharing; `readv`/`writev`, `mmap`, `sendfile`, `splice` |
| `references/review-checklist.md` | reviewing a change for allocations; reviewing a custom allocator; telling a leak from retention and from fragmentation with a runnable experiment; soak tests |

Related kit content: container guarantees and the short PMR rules in
`.claude/skills/cpp-stl/references/allocators-and-pmr.md`; cache, false sharing and bandwidth in
`.claude/skills/low-latency-hpc-engineering/references/memory-and-cache.md`; ownership and allocation
architecture in `.claude/skills/advanced-cpp-engineering/references/memory-and-ownership.md`.

## 1. Why allocation is banned from the hot path

A general-purpose allocator has a fast path and several slow ones. The fast path (a block of the right
size is cached for this thread or CPU) is a few instructions. The slow paths are what make the latency
tail:

- refilling or flushing the per-thread cache takes a lock that other threads may hold;
- growing the heap is a system call;
- the first write to each new page is a page fault;
- returning memory is a system call, and brings page faults back later;
- a block freed by another thread has to travel back to its owner.

None of these has an upper bound, and which call hits them is not under the caller's control. A faster
allocator moves the average; it does not remove the slow paths. Details and the commands that show each
one: `references/allocation-cost-and-detection.md`.

## 2. Decide in this order

1. **Find the allocations.** Do not read the code and guess: count them. A counting `operator new`
   in a test, then `heaptrack` on a realistic run.
2. **Remove what need not exist.** `reserve`, `string_view` parameters, values in place of
   `shared_ptr`, a template parameter in place of `std::function`, formatting into a preallocated
   buffer.
3. **Group what remains by lifetime**, because the lifetime picks the allocator:

   | Lifetime | Strategy | Standard tool | Custom when |
   |---|---|---|---|
   | whole process, sized at start-up | allocate once, never free | `reserve`, `std::array`, fixed-capacity containers | never |
   | one request, frame or message, dies together | arena | `std::pmr::monotonic_buffer_resource` over a reused buffer | you need markers, poisoning or no virtual call |
   | nested scratch work | stack arena with markers | none | usually |
   | many objects of one type, created and destroyed at a high rate | fixed-size pool | `std::pmr::unsynchronized_pool_resource` | you need a hard capacity, indices, or no virtual call |
   | mixed small sizes on one thread | size classes (slab) | `std::pmr::unsynchronized_pool_resource` | you need control of classes and upstream |
   | everything off the critical path | general-purpose allocator | the system `malloc` | a replacement, if a measurement of your workload says so |

4. **Decide where the bytes come from**: a region mapped at start-up, on huge pages where
   available, on the right NUMA node, pre-faulted and locked (`references/os-memory.md`).
5. **Decide the failure mode**: what happens when an arena or a pool is full. A null upstream
   resource turns a sizing error into an exception at the point of the error; a silent fall back to
   the heap hides it until production.
6. **Prove it**, and keep the proof in the test suite and the benchmark (section 5).

## 3. Rules

### Finding and removing allocations

- **Count, do not read.** Whether `std::string`, `std::function` or `std::any` allocates depends on
  the library and the value: 15 characters fit in a `std::string` on libstdc++ and MSVC, 22 on
  libc++; a `std::function` on libstdc++ allocates for any target that is not trivially copyable.
- **`reserve` at start-up** every vector, string and unordered container that the hot path fills.
- **Take `std::string_view` and `std::span`**, not `const std::string&` and `const std::vector&`,
  so callers need not build a container.
- **A path that can throw is a path that can allocate.** Keep exceptions for failures that end the
  operation.
- **`make_shared` is one allocation, `shared_ptr<T>(new T)` is two**; with `allocate_shared` the
  one allocation comes from your allocator.

### PMR

- **Buffer, resource, containers: declare in that order**, so destruction runs the other way. The
  resource must outlive every container and element that uses it.
- **Pass the resource every time.** A `pmr` container constructed or copied without one uses the
  default resource. In tests, set the default resource to `std::pmr::null_memory_resource()` so the
  omission throws.
- **Make elements `pmr` too**: `std::pmr::vector<std::pmr::string>` keeps the characters in the
  resource; `std::pmr::vector<std::string>` does not.
- **A monotonic resource never reuses freed memory.** `reserve` before filling; put a pool between
  it and a container that churns.
- **Do not rely on `release()` to rewind the initial buffer.** libstdc++ and libc++ do it; MSVC
  19.51 does not. Construct a new `monotonic_buffer_resource` over the buffer for each request.
- **`monotonic_buffer_resource` and `unsynchronized_pool_resource` are for one thread.**
- **`std::pmr::string` is not `std::string`.** `std::to_string`, `std::format` and `+` on
  `std::string` return `std::string` and use the global heap.

### Writing an allocator

- **Use `std::align` or checked integer arithmetic for alignment**, never a bounds check that forms
  a pointer past the block.
- **Free with what you allocated with**: the same function family, the same size, the same
  alignment. `std::aligned_alloc` does not exist in the Microsoft C runtime; `_aligned_malloc`
  pairs with `_aligned_free`.
- **Create every object with placement new or `std::construct_at` (C++20) and keep the pointer it
  returns.** Destroy with `std::destroy_at` (C++17) before the storage is reused.
- **Bytes from outside are not objects.** Read them with `std::memcpy`; `std::start_lifetime_as`
  (C++23) is in libstdc++ 16 and MSVC 19.51 only, so guard it with `__cpp_lib_start_lifetime_as`.
- **Compare and subtract only pointers into the same array.** For an ownership test, compare
  `std::uintptr_t` values or use `std::less`.
- **Say what happens at exhaustion and test it.** Return `nullptr`, throw, or grow: never fall back
  silently.
- **State the thread contract and assert it.** The trap of per-thread pools is an object freed on
  another thread.
- **Keep sanitizers useful**: poison what the allocator has not handed out, or build a mode that
  forwards every request to `operator new`.

### Replacement allocators

- **One allocator per process**, complete: a partial replacement or two allocators in one process is
  heap corruption.
- **Check the project's state and version before relying on old advice.** jemalloc's repository was
  archived in June 2025 and unarchived in March 2026 (5.4.0, 2026-09-17); "tcmalloc" is two
  different code bases; mimalloc's option names changed between major versions.
- **Compare on your workload, with latency percentiles and resident memory together**, over a run
  long enough to show fragmentation.

### Operating system

- **Map, place, pre-fault and lock at start-up.** `MAP_POPULATE` and `MAP_LOCKED` do not report
  failure to populate; `mlock` and `madvise(MADV_POPULATE_WRITE)` (Linux 5.14) do.
- **Transparent huge pages only help ranges aligned to the huge page size**, and the background
  collapse and compaction they bring are jitter: use explicit huge pages, or `madvise` mode on
  regions you pre-fault.
- **NUMA placement happens at first touch**, on the node of the touching thread. Pin the thread,
  then touch.
- **Machine-wide settings** (huge page reservation, THP mode, memory lock limits) are the
  administrator's: describe them, do not change them.

### Layout and copies

- **Lay out the hot record first**: members ordered by alignment, cold fields elsewhere, the size
  fixed by a `static_assert`.
- **Choose AoS or SoA from the hot loop**, and confirm with cache-miss counters on both.
- **Count the copies of each payload byte in the design** and give each a reason.

## 4. Common mistakes

| Mistake | What goes wrong | Correct form |
|---|---|---|
| `if (cursor + bytes > end)` in a bump allocator | forming the pointer past the block is undefined behaviour; the check can be removed | `std::align`, or compare `bytes` with `end - cursor` |
| rounding up an address without checking the alignment is a power of two | wrong alignment, silently | assert it; `std::align` requires it |
| `std::aligned_alloc(64, 100)` | the size is not a multiple of the alignment: the C standard says the call fails, glibc 2.39 returns a block anyway, so the result depends on the C library | round the size up; on Windows use `_aligned_malloc` |
| `::operator delete(p)` for memory from `::operator new(n, std::align_val_t{64})` | mismatched deallocation function: undefined behaviour | pass the same alignment to `operator delete` |
| casting a free slot to `Node*` and writing `next` over a destroyed `T`, or the reverse, without creating the object | reads and writes through a pointer to an object that does not exist | placement new for the link, `construct_at` for the `T` |
| `auto* h = reinterpret_cast<const Header*>(buffer);` on received bytes | no `Header` lives there; misaligned access | `std::memcpy` into a `Header` |
| an arena reset while a container that used it is still alive | the container's next access or its destructor touches released memory | destroy the containers first; scope the arena outside them |
| returning a `std::pmr` container whose resource is a local | the storage dies with the resource | a resource that outlives the result |
| `auto copy = pmr_container;` inside an arena-backed path | the copy allocates from the default resource | `Container copy(pmr_container, &resource);` |
| relying on `arena.release()` to reuse a stack buffer | on MSVC the buffer is not rewound and the heap is used | a new `monotonic_buffer_resource` per request |
| a pool that falls back to `new` when empty | the sizing error stays invisible and the heap returns to the hot path | return `nullptr` or throw; alarm on it |
| a thread-local pool, with objects handed to another thread and freed there | the slot joins the wrong thread's free list | free on the owner, or return through a queue |
| `mmap(... MAP_POPULATE ...)` taken as a guarantee | population failure is not reported | touch the pages or use `MADV_POPULATE_WRITE`, then `mlock` and check it |
| `madvise(MADV_HUGEPAGE)` on an unaligned region | huge pages are not used at fault time for the unaligned parts | align the region to 2 MiB |
| memory initialised on the main thread, used by pinned workers | all pages on the main thread's NUMA node | first touch on the worker |
| `LD_PRELOAD` of an allocator into a program that also links another | two allocators | one allocator; check with the allocator's verbose output |
| judging an allocator by a single-size `malloc`/`free` loop | measures only the fast path | the real workload, percentiles and RSS |
| reading growing RSS as a leak | may be fragmentation or retention | compare bytes in use with RSS (`references/review-checklist.md`) |

## 5. Proof to keep

| Claim | Evidence |
|---|---|
| The hot path does not allocate | a unit test with a counting `operator new` or counting upstream resource asserting zero; `heaptrack` showing no stacks from the hot functions |
| It does not enter the kernel for memory | `strace -f -c -e trace=%memory` over the steady state; `perf stat -e page-faults` reading zero for the window |
| The allocator is correct | its tests pass under ASan and UBSan with poisoning on, and under TSan for the thread contract; a randomised allocate-and-free test against a model |
| It is worth having | the latency distribution (p50 to p99.99 and maximum) and resident memory, before and after, on the real workload |
| Memory is stable | a soak run where bytes in use and RSS reach a plateau (`references/review-checklist.md`) |
| Memory is where it should be | `numastat -p`, `/proc/<pid>/numa_maps`, `AnonHugePages` in `/proc/<pid>/smaps` |

## 6. Trade-offs to state

- **A custom allocator is unsafe code to maintain.** It hides memory errors from sanitizers unless
  it is written to cooperate, and every one needs its own tests. Use the standard `pmr` resources
  unless a measurement or a missing capability says otherwise.
- **Arenas and pools trade memory for time.** They hold their peak; sizing is part of the design
  and a wrong size is a production incident, not a slowdown.
- **PMR changes types and adds an indirect call.** `std::pmr::string` does not convert to
  `std::string` without a copy, and the interfaces of a code base have to follow.
- **Huge pages and locked memory are taken from the rest of the machine**, and transparent huge
  pages can add jitter.
- **Platform reach.** The operating-system parts are Linux-first; what was checked for Windows is
  marked, and macOS was not examined.

## Related skills

- `.claude/skills/cpp-stl/SKILL.md`: container guarantees, invalidation, the short PMR rules.
- `.claude/skills/cpp-standards/SKILL.md`: which standard and which compiler has a feature; feature-test macros.
- `.claude/skills/low-latency-hpc-engineering/SKILL.md`: cache and TLB mechanics, false sharing, NUMA and bandwidth, measurement method.
- `.claude/skills/advanced-cpp-engineering/SKILL.md`: ownership and allocation architecture across a system.
- `.claude/skills/cpp-testing/SKILL.md`: sanitizer builds and test structure.
- `.claude/skills/cpp-lock-free-concurrency/SKILL.md`: lock-free free lists, ABA and memory reclamation.
- `.claude/skills/cpp-computer-architecture/SKILL.md`: cache geometry, TLB reach and page walks, thread placement, from the hardware side.
