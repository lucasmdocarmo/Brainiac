# Memory from the operating system: mapping, huge pages, locking, NUMA

Where an arena's bytes come from, and how to make sure they are present, large-paged, resident and on
the right NUMA node before the critical path starts. Linux is the primary platform; every flag was
checked against the man pages and kernel documentation on 2026-11-26. Windows equivalents are given
where they were checked against Microsoft's documentation.

The first program was compiled and run on GCC 16.2 and Clang 23.1 (Linux, also under ASan and UBSan)
and on MSVC 19.51 (its Windows branch). The `mbind` program was compiled and run on GCC and Clang. The
libnuma program could not be compiled: Compiler Explorer has no libnuma headers.

Commands that write under `/proc` or `/sys`, reserve huge pages or change limits affect the whole
machine and need administrator rights. They are shown to be explained; the user decides and runs them.

## 1. The start-up sequence for latency-critical memory

1. **Map** every region the steady state needs, once, at start-up (`mmap`).
2. **Choose the page size**: explicit huge pages if the machine has them reserved, otherwise
   transparent huge pages by request, otherwise base pages.
3. **Place** it on the NUMA node of the thread that will use it, before touching it.
4. **Pre-fault** it: touch every page, or ask the kernel to populate it.
5. **Lock** it so it cannot be swapped out (`mlock`).
6. **Carve** it with an arena or pools (`references/writing-allocators.md`). From here on the
   critical path makes no memory system call and takes no page fault.
7. **Verify**: `perf stat -e page-faults,major-faults` over the measurement window reads zero for
   the critical threads, and `strace -f -c -e trace=%memory` shows no `mmap`, `munmap`, `brk` or
   `madvise` after start-up.

## 2. `mmap` flags that matter here

All from `mmap(2)`.

| Flag | Since | Meaning | Trap |
|---|---|---|---|
| `MAP_ANONYMOUS` | | not backed by a file; contents start as zero | pass `fd` -1 and offset 0 for portability |
| `MAP_PRIVATE` | | copy-on-write, changes not shared | |
| `MAP_POPULATE` | 2.5.46 (private mappings: 2.6.23) | pre-fault the page tables | `mmap` does **not** fail when population fails; a later access can still fault |
| `MAP_LOCKED` | 2.5.37 | lock as `mlock` would, and try to populate | weaker than `mlock`: no `ENOMEM` if population fails, so major faults may happen later. The man page says to use `mmap` plus `mlock` when faults are not acceptable |
| `MAP_NORESERVE` | | do not reserve swap space | a write can get `SIGSEGV` when no memory is available |
| `MAP_HUGETLB` | 2.6.32 | allocate from the explicit huge page pool | fails with `ENOMEM` when the pool is too small |
| `MAP_HUGE_2MB`, `MAP_HUGE_1GB` | 3.8 | with `MAP_HUGETLB`, select the huge page size | defined in `<linux/mman.h>`; the size is encoded as its base-2 logarithm shifted by `MAP_HUGE_SHIFT` |
| `MAP_FIXED_NOREPLACE` | 4.17 | place at the address or fail with `EEXIST` | plain `MAP_FIXED` silently replaces existing mappings |

For huge page mappings the length is rounded up to a multiple of the huge page size by the kernel, and
`munmap` needs an address and length that are both multiples of it.

`madvise(2)` values used with these mappings: `MADV_HUGEPAGE` and `MADV_NOHUGEPAGE` (2.6.38),
`MADV_POPULATE_READ` and `MADV_POPULATE_WRITE` (5.14; unlike `MAP_POPULATE` they report failure),
`MADV_COLLAPSE` (6.1; a synchronous best-effort collapse into transparent huge pages),
`MADV_DONTNEED` (the pages are dropped; the next access to an anonymous private mapping gets zero-filled
pages, with a page fault), `MADV_FREE` (4.5; the kernel may free the pages later, under memory
pressure), `MADV_DONTDUMP` (3.4; leave a large region out of core dumps).

## 3. Huge pages

A TLB entry covers one page. With 2 MiB pages each entry covers 512 times what a 4 KiB entry covers. The effect on a given program is a measurement:
`perf stat -e dTLB-load-misses,dTLB-store-misses`, before and after.

**Explicit huge pages (hugetlb).** A pool reserved by the administrator and set aside from the
memory other allocations use.

```bash
# Read-only: what exists now.
grep -i huge /proc/meminfo          # HugePages_Total, HugePages_Free, HugePages_Rsvd, Hugepagesize
ls /sys/kernel/mm/hugepages/        # one directory per supported size: hugepages-2048kB, hugepages-1048576kB

# Machine-wide, administrator only, run by the user:
#   kernel command line, the most reliable method because memory is not yet fragmented:
#       hugepagesz=1G hugepages=8 hugepagesz=2M hugepages=1024
#   at run time (may get fewer pages than asked for):
#       echo 1024 > /proc/sys/vm/nr_hugepages
```

- x86-64 supports 2 MiB and, where the CPU has the feature, 1 GiB pages. The kernel documentation
  calls reservation on the kernel command line the most reliable method.
- The program asks with `MAP_HUGETLB`, optionally with the size flag. If the pool cannot satisfy the
  request, `mmap` fails: handle it, as the example does.
- A reservation that is too small shows up as a start-up failure, which is what you want; a pool that
  is too large is memory nothing else can use.

**Transparent huge pages (THP).** The kernel backs ordinary anonymous memory with huge pages by itself.

```bash
cat /sys/kernel/mm/transparent_hugepage/enabled   # always, madvise or never; the active one is in brackets
cat /sys/kernel/mm/transparent_hugepage/defrag    # always, defer, defer+madvise, madvise or never
grep AnonHugePages /proc/<pid>/smaps              # per mapping: how much is in huge pages
grep thp_ /proc/vmstat                            # thp_fault_alloc, thp_fault_fallback, thp_collapse_alloc
```

- In `madvise` mode only ranges marked with `madvise(addr, len, MADV_HUGEPAGE)` are eligible. In
  `always` mode all anonymous memory is, and `MADV_NOHUGEPAGE` opts a range out.
- The kernel allocates a huge page at fault time only for a range aligned to the huge page size.
  `mmap` aligns to the base page, so map 2 MiB extra and trim, as the example does.
- **The latency cost.** The `khugepaged` daemon scans and collapses base pages into huge pages in the
  background, and depending on the `defrag` setting a page fault may stall while the kernel compacts
  memory to build a huge page (`compact_stall` in `/proc/vmstat` counts those). A service with a
  tail-latency target therefore either uses explicit huge pages, or uses THP in `madvise` mode on
  regions it pre-faults at start-up, so the huge pages are built before the critical path runs.
- **The memory cost.** A huge page is resident as a whole: `madvise(2)` gives the example of a 2 MiB
  mapping that touches one byte and wires 2 MiB.
- Allocators have their own THP switches (`references/replacement-allocators.md`).

## 4. Pre-faulting and locking

- **First touch.** An anonymous mapping has no physical pages until each page is written. Every first
  write is a page fault. Pre-fault by writing one byte per page (reading is not enough: a read of
  untouched anonymous memory can map the shared zero page), with `MAP_POPULATE`, or with
  `madvise(MADV_POPULATE_WRITE)` on Linux 5.14 and later, which reports failure.
- **`mlock(addr, len)`** guarantees the pages are resident when it returns and stay resident.
  **`mlockall(MCL_CURRENT | MCL_FUTURE)`** does it for everything mapped now and later;
  `MCL_ONFAULT` (4.4) locks pages as they are faulted in and does not populate. With `MCL_FUTURE`, a
  later `mmap`, `malloc` or stack growth fails when it would exceed the limit.
- **The limit** is `RLIMIT_MEMLOCK` (`ulimit -l`); a process with `CAP_IPC_LOCK` is exempt.
  `mlock` fails with `ENOMEM` or `EPERM` when it does not apply. Check the result. Without
  `CAP_IPC_LOCK`, `mlockall(MCL_CURRENT)` compares the whole virtual size of the process
  (`total_vm`), not what is resident, with the limit (`mm/mlock.c`), so it can fail where locking
  one region with `mlock` succeeds.
- **Stacks.** `mlock(2)` advises real-time programs to touch enough stack before the critical
  section, by calling a function with a large automatic array and writing to it, so stack growth does
  not fault later.
- Memory locks are not inherited by a child created with `fork` and are removed by `execve`.

```cpp
// C++17
// One region for a whole arena, taken from the operating system once at start-up:
// huge pages when the machine has them reserved, otherwise normal pages aligned to 2 MiB with
// a transparent-huge-page hint; pre-faulted, and locked in RAM if the limits allow it.
#include <cassert>
#include <cerrno>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <memory_resource>
#include <system_error>
#include <vector>

#if defined(_WIN32)
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#else
#include <linux/mman.h>   // MAP_HUGE_2MB
#include <sys/mman.h>
#include <sys/resource.h>
#include <unistd.h>
#endif

class MappedRegion {
public:
    static constexpr std::size_t huge_page_bytes = 2 * 1024 * 1024;

    explicit MappedRegion(std::size_t bytes)
        : bytes_((bytes + huge_page_bytes - 1) / huge_page_bytes * huge_page_bytes) {
#if defined(_WIN32)
        // Normal pages. Large pages need MEM_LARGE_PAGES, a size that is a multiple of
        // GetLargePageMinimum() and the SeLockMemoryPrivilege privilege: see the text.
        base_ = VirtualAlloc(nullptr, bytes_, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
        if (base_ == nullptr) {
            throw std::system_error(static_cast<int>(GetLastError()), std::system_category(), "VirtualAlloc");
        }
#else
        const int protection = PROT_READ | PROT_WRITE;
        // 1. Explicit huge pages from the pool the administrator reserved. Fails with ENOMEM
        //    when the pool is empty or too small.
        void* region = mmap(nullptr, bytes_, protection, MAP_PRIVATE | MAP_ANONYMOUS | MAP_HUGETLB | MAP_HUGE_2MB, -1, 0);
        if (region != MAP_FAILED) {
            base_ = region;
            huge_ = true;
            return;
        }
        // 2. Normal pages. mmap aligns to the base page only, so map 2 MiB more than needed
        //    and return the unaligned head and tail: transparent huge pages are used directly
        //    only for ranges aligned to the huge page size.
        const std::size_t mapped = bytes_ + huge_page_bytes;
        region = mmap(nullptr, mapped, protection, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        if (region == MAP_FAILED) {
            throw std::system_error(errno, std::generic_category(), "mmap");
        }
        const auto start = reinterpret_cast<std::uintptr_t>(region);
        const std::uintptr_t aligned = (start + huge_page_bytes - 1) / huge_page_bytes * huge_page_bytes;
        const std::size_t head = static_cast<std::size_t>(aligned - start);
        auto* const first = static_cast<std::byte*>(region);
        if (head != 0) {
            (void)munmap(first, head);
        }
        if (huge_page_bytes - head != 0) {
            (void)munmap(first + head + bytes_, huge_page_bytes - head);
        }
        base_ = first + head;
        // A hint, not a request that can fail the program: it returns EINVAL when the kernel
        // was built without transparent huge pages.
        (void)madvise(base_, bytes_, MADV_HUGEPAGE);
#endif
    }
    MappedRegion(const MappedRegion&) = delete;
    MappedRegion& operator=(const MappedRegion&) = delete;
    ~MappedRegion() {
#if defined(_WIN32)
        (void)VirtualFree(base_, 0, MEM_RELEASE);
#else
        (void)munmap(base_, bytes_);
#endif
    }

    // Writes one byte in every base page so that the page faults happen now, not on the hot path.
    void prefault() noexcept {
        auto* const first = static_cast<volatile unsigned char*>(base_);
        for (std::size_t offset = 0; offset < bytes_; offset += page_bytes()) {
            first[offset] = 0;
        }
    }

    // Keeps the pages in RAM. Returns false when the limit on locked memory is too low
    // (RLIMIT_MEMLOCK on Linux, the minimum working set size on Windows).
    [[nodiscard]] bool lock() noexcept {
#if defined(_WIN32)
        return VirtualLock(base_, bytes_) != 0;
#else
        return mlock(base_, bytes_) == 0;
#endif
    }

    [[nodiscard]] void* data() const noexcept { return base_; }
    [[nodiscard]] std::size_t size() const noexcept { return bytes_; }
    [[nodiscard]] bool explicit_huge_pages() const noexcept { return huge_; }

    [[nodiscard]] static std::size_t page_bytes() noexcept {
#if defined(_WIN32)
        SYSTEM_INFO info;
        GetSystemInfo(&info);
        return info.dwPageSize;
#else
        return static_cast<std::size_t>(sysconf(_SC_PAGESIZE));
#endif
    }

private:
    std::size_t bytes_;
    void* base_ = nullptr;
    bool huge_ = false;
};

// Page faults of this process so far (minor and major). Linux and other POSIX systems.
long page_faults() noexcept {
#if defined(_WIN32)
    return 0;
#else
    rusage usage{};
    (void)getrusage(RUSAGE_SELF, &usage);
    return usage.ru_minflt + usage.ru_majflt;
#endif
}

int main() {
    MappedRegion region(16 * 1024 * 1024);
    assert(reinterpret_cast<std::uintptr_t>(region.data()) % MappedRegion::page_bytes() == 0);

    const long before = page_faults();
    region.prefault();
    const long first_pass = page_faults() - before;
    region.prefault();                                   // the pages are present: no new faults
    const long second_pass = page_faults() - before - first_pass;
    const bool locked = region.lock();
    std::printf("explicit huge pages: %d, faults on first touch: %ld, on second: %ld, locked: %d\n",
                region.explicit_huge_pages() ? 1 : 0, first_pass, second_pass, locked ? 1 : 0);
#if !defined(_WIN32)
    assert(first_pass > 0 && second_pass < first_pass);
#endif

    // The region is the buffer of an arena. The null upstream turns exhaustion into an
    // exception instead of a silent fall back to the heap.
    std::pmr::monotonic_buffer_resource arena(region.data(), region.size(), std::pmr::null_memory_resource());
    std::pmr::vector<std::uint64_t> values(&arena);
    values.resize(1'000'000, 42);
    assert(values.back() == 42);
}
```

Output on the Compiler Explorer host (Linux x86-64, 2026-11-26): no explicit huge pages, 8 faults on
the first touch of 16 MiB (one per 2 MiB: transparent huge pages were used), none on the second, and
the lock succeeded. Under ASan the first touch took 520 faults.

## 5. NUMA

On a machine with several memory nodes, the default policy is local allocation: a page is allocated on
the node of the CPU that causes the allocation, which means at first touch, not at `malloc` or `mmap`
(`set_mempolicy(2)`). Three consequences:

- Memory initialised by the main thread lands on the main thread's node, wherever the worker runs
  later. Initialise, or at least pre-fault, on the thread that will use the memory, after pinning
  that thread.
- A thread that migrates to another node leaves its memory behind. Pin the critical threads.
- A general-purpose allocator may hand a thread a block that another thread on another node touched
  first. Per-thread arenas and pools carved from node-local regions avoid it.

**Without code changes** (`numactl(8)`):

```bash
numactl --hardware                                   # nodes, their CPUs and memory, and the distance table
numactl --cpunodebind=0 --membind=0 ./app            # run on node 0's CPUs, allocate only from node 0
numactl --cpunodebind=0 --preferred=0 ./app          # prefer node 0, fall back when it is full
numactl --interleave=all ./app                       # spread pages round-robin over the nodes
numastat -p <pid>                                    # per-node memory of a process
cat /proc/<pid>/numa_maps                            # policy and node placement of each mapping
```

`--membind` is strict: allocation fails when the nodes are full, where `--preferred` falls back.
Interleaving optimises for bandwidth, not latency (`mbind(2)`).

**From the program.** `mbind(addr, len, mode, nodemask, maxnode, flags)` sets the policy of a range:
`MPOL_BIND` (strict), `MPOL_PREFERRED`, `MPOL_INTERLEAVE`, `MPOL_LOCAL` (3.8), `MPOL_DEFAULT`. By
default it affects only pages allocated afterwards, so call it before the first touch;
`MPOL_MF_MOVE` asks the kernel to move pages that already exist, and `MPOL_MF_STRICT` makes the call
fail with `EIO` when existing pages do not follow the policy. `set_mempolicy` sets the calling thread's
default policy. glibc has no wrapper for either; libnuma's `<numaif.h>` declares them (link with
`-lnuma`).

```cpp
// C++17
// Linux: bind a mapping to one NUMA node before it is touched, with the mbind system call.
// glibc has no wrapper for mbind; libnuma's <numaif.h> declares one. This program uses the
// raw system call so that it builds without libnuma.
#include <cerrno>
#include <cstddef>
#include <cstdio>
#include <cstring>

#if defined(__linux__)
#include <linux/mempolicy.h>   // MPOL_BIND, MPOL_MF_STRICT
#include <sys/mman.h>
#include <sys/syscall.h>
#include <unistd.h>

int main() {
    constexpr std::size_t bytes = 4 * 1024 * 1024;
    void* const region = mmap(nullptr, bytes, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (region == MAP_FAILED) {
        return 1;
    }

    // One bit per node; bit 0 is node 0. maxnode is the number of bits the kernel may read.
    const unsigned long nodes = 1UL << 0;
    const unsigned long maxnode = sizeof(nodes) * 8;
    const long status = syscall(SYS_mbind, region, bytes, MPOL_BIND, &nodes, maxnode, MPOL_MF_STRICT);
    if (status != 0) {
        // ENOSYS: the kernel has no NUMA support. EPERM or EINVAL: the node is not allowed
        // by the cpuset of the process (common in containers).
        std::printf("mbind failed: %s\n", std::strerror(errno));
    }

    // The policy applies to pages allocated from now on: this first touch places them.
    std::memset(region, 0, bytes);
    return munmap(region, bytes) == 0 ? 0 : 1;
}
#else
int main() {}   // mbind is a Linux system call
#endif
```

**libnuma** (`numa(3)`) wraps the same system calls. `numa_available()` must be called first; if it
returns -1 every other function is undefined. `numa_alloc_onnode(size, node)`, `numa_alloc_local(size)`
and `numa_alloc_interleaved(size)` round the size up to whole pages and are documented as slow compared
with `malloc`: use them for a few large regions and carve those. Memory is released with
`numa_free(start, size)`. `numa_node_of_cpu(cpu)` maps a CPU to its node; `numa_run_on_node(node)`
restricts the calling task to a node's CPUs.

Not compiled (no libnuma on Compiler Explorer; only the fallback branch was built). Every call was
checked against `numa(3)`:

```cpp
// C++17
// Linux with libnuma (link with -lnuma): memory for a worker placed on the NUMA node of the
// CPU the worker is pinned to.
#include <cstddef>
#include <cstdio>
#include <cstring>

#if defined(__linux__) && defined(__has_include)
#if __has_include(<numa.h>)
#define HAVE_LIBNUMA 1
#endif
#endif

#if defined(HAVE_LIBNUMA)
#include <numa.h>
#include <sched.h>

int main() {
    if (numa_available() < 0) {          // must be checked first: every other call is undefined otherwise
        std::puts("no NUMA support in this kernel");
        return 0;
    }
    const int cpu = sched_getcpu();
    const int node = numa_node_of_cpu(cpu);
    std::printf("cpu %d is on node %d; highest node %d\n", cpu, node, numa_max_node());

    // Page-granular: the size is rounded up to whole pages, and the call is slow compared
    // with malloc. Use it for a few large regions, then carve them with an arena or a pool.
    constexpr std::size_t bytes = 8 * 1024 * 1024;
    void* const region = numa_alloc_onnode(bytes, node);
    if (region == nullptr) {
        return 1;
    }
    // The policy is recorded at allocation; the physical pages are assigned when they are
    // first touched. Touch them now, on the thread that will use them.
    std::memset(region, 0, bytes);
    numa_free(region, bytes);            // the size must be passed back
    return 0;
}
#else
int main() {
    std::puts("libnuma headers not available");
}
#endif
```

**Verify placement**, do not assume it: `numastat -p <pid>` and `/proc/<pid>/numa_maps` after warm-up.

## 6. Windows

Checked against Microsoft's documentation; the first example's Windows branch (plain `VirtualAlloc` and
`VirtualLock`) was compiled and run on MSVC 19.51.

- `VirtualAlloc(nullptr, size, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE)` is the anonymous mapping;
  `VirtualFree(p, 0, MEM_RELEASE)` releases it.
- **Large pages**: add `MEM_LARGE_PAGES`. It must be combined with `MEM_RESERVE | MEM_COMMIT` in one
  call, the size and alignment must be multiples of `GetLargePageMinimum()`, and the account needs
  the `SeLockMemoryPrivilege` privilege, enabled with `AdjustTokenPrivileges`. Large-page memory is
  always read-write and non-pageable. The documentation advises allocating all of it once at
  start-up, because contiguous physical memory becomes hard to find on a long-running system.
- `VirtualLock(p, size)` locks pages into physical memory. The number of pages a process can lock is
  bounded by its minimum working set size (the call returned failure in the Compiler Explorer run).
- `VirtualAllocExNuma` takes a preferred NUMA node.
- The large-page path and the NUMA call were not compiled or run for this skill.

## Sources

Retrieved 2026-11-26.

- Linux man-pages, `https://man7.org/linux/man-pages/`: `man2/mmap.2.html`, `man2/madvise.2.html`,
  `man2/mlock.2.html`, `man2/mbind.2.html`, `man2/set_mempolicy.2.html`, `man2/getrusage.2.html`,
  `man3/numa.3.html`, `man7/numa.7.html`, `man8/numactl.8.html`, `man8/numastat.8.html`,
  `man5/proc_pid_smaps.5.html`.
- Kernel documentation, `https://docs.kernel.org/admin-guide/mm/`: `hugetlbpage.html`,
  `transhuge.html`, `numa_memory_policy.html`.
- Microsoft, `https://learn.microsoft.com/en-us/windows/win32/`:
  `api/memoryapi/nf-memoryapi-virtualalloc`, `memory/large-page-support`,
  `api/memoryapi/nf-memoryapi-virtuallock`, `api/memoryapi/nf-memoryapi-virtualallocexnuma`.
