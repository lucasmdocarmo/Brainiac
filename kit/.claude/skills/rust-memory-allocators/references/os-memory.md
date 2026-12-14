# Memory from the operating system: `mmap`, huge pages, locking, pre-faulting, NUMA

Read this when a service takes its memory at start-up and must not page-fault, miss the TLB more
than necessary or touch memory on the wrong NUMA node afterwards. Linux is the platform
described. Every call was checked against the Linux man-pages (man7.org), the kernel
documentation (docs.kernel.org) and the crate documentation on docs.rs on 2026-11-26.

The examples were built and run on the Rust Playground (stable 1.100.0, edition 2024, Linux
x86-64, and again on 1.100.1 on 2026-12-07), are clean under Clippy 0.1.100 and unchanged by
rustfmt. Miri does not implement `madvise`, `mlock` or `mmap` flags beyond
`MAP_PRIVATE | MAP_ANONYMOUS`, so only a reduced copy of the `libc` example (plain `mmap`, the
slice, pre-faulting and `munmap`) was run under Miri, clean with Stacked Borrows and with Tree
Borrows. The first-touch example stops under Miri at `sched_getcpu`. The system calls themselves
were exercised by running the programs.

## What the kernel does behind an allocation

- **Virtual first, physical later.** `mmap` returns address space. A page gets physical memory
  when it is first touched: that is a page fault, handled in the kernel. Anonymous memory starts
  as zeros (`mmap(2)`, `MAP_ANONYMOUS`).
- **A fault on the hot path is latency.** A minor fault needs no I/O; a major fault waits for
  the disk (`perf_event_open(2)` describes the two counters). Neither belongs in a hot loop.
  The cure is to make the faults happen at start-up: populate, pre-fault, lock.
- **The TLB caches address translations** per page. A larger page covers more memory per entry;
  the kernel's transparent huge page document names the two effects: faster TLB misses and
  fewer of them. Whether that matters for a workload is a measurement:
  `perf stat -e dTLB-loads,dTLB-load-misses` (or `perf stat -d -d`) before and after.
- **Memory can be taken back.** Unlocked pages can be swapped out or, for file mappings, dropped
  and read again later. `mlock` prevents that.

## The crates

| Crate | Version (2026-11-26) | Level | Notes |
|---|---|---|---|
| `memmap2` | 0.9.12, MSRV 1.65 | Safe wrapper types `Mmap`, `MmapMut`, builder `MmapOptions` | Anonymous maps are safe to create. File-backed constructors are `unsafe`: the documentation explains that the file can be changed by another process while it is mapped |
| `rustix` | 1.1.6, MSRV 1.65 | Typed system calls: `rustix::mm::{mmap_anonymous, munmap, madvise, mlock, mlockall}` with `MapFlags`, `ProtFlags`, `Advice` | Needs its `mm` feature. `mmap_anonymous` and `madvise` are `unsafe fn`; `mlockall` is safe |
| `nix` | 0.32.0 (docs.rs build failed for 0.32.0 and 0.31.4; read 0.31.3 or the source) | Typed system calls: `nix::sys::mman::{mmap_anonymous, munmap, madvise, mlock, mlockall}` with `MapFlags`, `ProtFlags`, `MmapAdvise` | Works with `NonNull<c_void>`; `mmap_anonymous`, `munmap`, `madvise` and `mlock` are `unsafe fn` |
| `libc` | 0.2.191 | Raw declarations: `mmap`, `munmap`, `madvise`, `mlock`, `mlockall`, `sched_setaffinity` and the constants | Everything is `unsafe` and returns C error codes. No wrappers for `mbind` or `set_mempolicy`; only the numbers `SYS_mbind`, `SYS_set_mempolicy` for `libc::syscall` |

Name map for the calls used below:

| Linux | `memmap2` 0.9 | `rustix` 1.1 (`rustix::mm`) | `nix` 0.32 (`nix::sys::mman`) | `libc` |
|---|---|---|---|---|
| `MAP_POPULATE` | `MmapOptions::populate()` | `MapFlags::POPULATE` | `MapFlags::MAP_POPULATE` | `MAP_POPULATE` |
| `MAP_HUGETLB`, 2 MiB | `MmapOptions::huge(Some(21))` | `MapFlags::HUGETLB`, `HUGE_2MB` | `MapFlags::MAP_HUGETLB`, `MAP_HUGE_2MB` | `MAP_HUGETLB`, `MAP_HUGE_2MB` |
| `MADV_HUGEPAGE` | `Advice::HugePage` | `Advice::LinuxHugepage` | `MmapAdvise::MADV_HUGEPAGE` | `MADV_HUGEPAGE` |
| `MADV_POPULATE_WRITE` | `Advice::PopulateWrite` | `Advice::LinuxPopulateWrite` | `MmapAdvise::MADV_POPULATE_WRITE` | `MADV_POPULATE_WRITE` |
| `mlock` | `MmapMut::lock()` | `mlock` | `mlock` | `mlock` |
| `mlockall(MCL_CURRENT \| MCL_FUTURE)` | none | `mlockall(MlockAllFlags::CURRENT \| FUTURE)` | `mlockall(MlockAllFlags::MCL_CURRENT \| MCL_FUTURE)` | `mlockall` |

Only the `memmap2` and `libc` columns were compiled; the Playground builds `rustix` without its
`mm` feature and does not carry `nix`.

## A start-up arena with no later faults: `memmap2`

```rust
// Linux. memmap2 0.9: an anonymous mapping that is populated, advised and locked.
use memmap2::{Advice, MmapMut, MmapOptions};
use std::io;

const REGION: usize = 4 * 1024 * 1024; // a multiple of the 2 MiB huge page size

/// Maps `len` bytes for a start-up arena and removes every page fault from its later use.
fn map_arena(len: usize) -> io::Result<MmapMut> {
    // Explicit huge pages first: MAP_HUGETLB with the 2 MiB size (2^21). This fails unless
    // the administrator reserved huge pages (/proc/sys/vm/nr_hugepages).
    let huge = MmapOptions::new()
        .len(len)
        .huge(Some(21))
        .populate()
        .map_anon();
    let map = match huge {
        Ok(map) => map,
        Err(_) => {
            // Normal pages, populated by the kernel (MAP_POPULATE)...
            let map = MmapOptions::new().len(len).populate().map_anon()?;
            // ...and a request for transparent huge pages. It is only a hint; the result
            // depends on /sys/kernel/mm/transparent_hugepage/enabled.
            if let Err(error) = map.advise(Advice::HugePage) {
                eprintln!("MADV_HUGEPAGE not applied: {error}");
            }
            map
        }
    };
    // MAP_POPULATE does not report failure. MADV_POPULATE_WRITE (Linux 5.14) does, and it
    // makes every page writable now, so the first write later is not a fault either.
    if let Err(error) = map.advise(Advice::PopulateWrite) {
        eprintln!("MADV_POPULATE_WRITE not applied: {error}");
    }
    // Keep the pages in RAM. Fails with ENOMEM or EPERM when RLIMIT_MEMLOCK is too low.
    if let Err(error) = map.lock() {
        eprintln!("mlock not applied: {error}");
    }
    Ok(map)
}

fn main() -> io::Result<()> {
    let mut arena = map_arena(REGION)?;
    assert_eq!(arena.len(), REGION);
    // Anonymous memory starts as zeros, and the mapping is page-aligned.
    assert!(arena.iter().all(|&byte| byte == 0));
    assert_eq!(arena.as_ptr().addr() % 4096, 0);

    arena[..5].copy_from_slice(b"ready");
    assert_eq!(&arena[..5], b"ready");
    Ok(())
    // Dropping the `MmapMut` unmaps the region.
}
```

## The same through `libc`, with pre-faulting and `mlockall`

Without `CAP_IPC_LOCK`, `mlockall(MCL_CURRENT)` succeeds only if the whole virtual size of the
process (`total_vm`, reserved but untouched mappings included) fits in `RLIMIT_MEMLOCK`; otherwise it
fails with `ENOMEM` (Linux `mm/mlock.c`, the `mlockall` system call). A process with a few MiB resident
can still be refused. `.claude/skills/rust-embedded-os-systems/references/linux-threads-and-timers.md`
shows a measured case and how to grant the capability or raise the limit.

```rust
// Linux. The same steps through `libc`, with every call checked.
use std::io;
use std::ptr::{self, NonNull};

/// An anonymous private mapping. Unmapped on drop.
struct Mapping {
    start: NonNull<u8>,
    len: usize,
}

impl Mapping {
    /// Maps `len` bytes of zeroed memory, readable and writable.
    fn anonymous(len: usize, extra_flags: libc::c_int) -> io::Result<Self> {
        // SAFETY: a null address lets the kernel choose the placement, so no existing
        // mapping is replaced; with MAP_ANONYMOUS the file descriptor is -1 and the offset 0.
        let address = unsafe {
            libc::mmap(
                ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | extra_flags,
                -1,
                0,
            )
        };
        if address == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        let start = NonNull::new(address.cast::<u8>())
            .ok_or_else(|| io::Error::other("mmap returned a null address"))?;
        Ok(Self { start, len })
    }

    /// Gives the kernel advice about the whole mapping (`madvise(2)`).
    fn advise(&self, advice: libc::c_int) -> io::Result<()> {
        // SAFETY: the range is exactly this live mapping. The advice values this program
        // passes do not discard the contents of the pages.
        let result = unsafe { libc::madvise(self.start.as_ptr().cast(), self.len, advice) };
        if result == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    /// Locks the mapping into RAM (`mlock(2)`).
    fn lock(&self) -> io::Result<()> {
        // SAFETY: the range is exactly this live mapping.
        let result = unsafe { libc::mlock(self.start.as_ptr().cast(), self.len) };
        if result == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    fn as_mut_slice(&mut self) -> &mut [u8] {
        // SAFETY: the mapping is `len` bytes, readable, writable and zero-initialised by the
        // kernel; `&mut self` makes this the only reference into it.
        unsafe { std::slice::from_raw_parts_mut(self.start.as_ptr(), self.len) }
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: `start` and `len` describe a mapping created by `mmap` in `anonymous` that
        // has not been unmapped; no reference into it can outlive `self`.
        unsafe { libc::munmap(self.start.as_ptr().cast(), self.len) };
    }
}

/// The page size, from `sysconf(_SC_PAGESIZE)`.
fn page_size() -> usize {
    // SAFETY: `sysconf` has no preconditions.
    let size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    usize::try_from(size).unwrap_or(4096)
}

/// Touches one byte per page so that every page is backed before the hot path runs.
/// This is the portable form of pre-faulting; it also works for memory from `Vec`.
fn prefault(memory: &mut [u8], page: usize) {
    for first_byte in memory.iter_mut().step_by(page) {
        // A volatile write, so that the compiler keeps a store it could prove redundant.
        // SAFETY: `first_byte` is a valid, exclusive reference to one byte.
        unsafe { ptr::write_volatile(first_byte, 0) };
    }
}

fn main() -> io::Result<()> {
    const LEN: usize = 4 * 1024 * 1024;
    let page = page_size();

    // Explicit 2 MiB huge pages if the system has them reserved, normal pages otherwise.
    let mut mapping = Mapping::anonymous(
        LEN,
        libc::MAP_HUGETLB | libc::MAP_HUGE_2MB | libc::MAP_POPULATE,
    )
    .or_else(|_| Mapping::anonymous(LEN, libc::MAP_POPULATE))?;

    for (name, advice) in [
        ("MADV_HUGEPAGE", libc::MADV_HUGEPAGE),
        ("MADV_POPULATE_WRITE", libc::MADV_POPULATE_WRITE),
    ] {
        if let Err(error) = mapping.advise(advice) {
            eprintln!("{name} not applied: {error}");
        }
    }
    if let Err(error) = mapping.lock() {
        eprintln!("mlock not applied: {error}");
    }
    prefault(mapping.as_mut_slice(), page);
    assert!(mapping.as_mut_slice().iter().all(|&byte| byte == 0));

    // Memory from the global allocator can be pre-faulted the same way. `vec![0; n]` may
    // get its zeros from untouched pages, so it does not by itself fault anything in.
    let mut heap = vec![0_u8; 1 << 20];
    prefault(&mut heap, page);

    // For the whole process, once, after start-up allocation: lock everything mapped now
    // and everything mapped later.
    // SAFETY: `mlockall` has no memory-safety preconditions.
    if unsafe { libc::mlockall(libc::MCL_CURRENT | libc::MCL_FUTURE) } != 0 {
        eprintln!("mlockall not applied: {}", io::Error::last_os_error());
    }
    println!("page size {page}, mapping of {LEN} bytes ready");
    Ok(())
}
```

On the Playground this prints `mlockall not applied: Cannot allocate memory (os error 12)`: the
sandbox's `RLIMIT_MEMLOCK` is too low to lock the whole process. A service must treat that
message as a configuration error, not ignore it.

## What each step guarantees

| Step | What the man page says | What it does not do |
|---|---|---|
| `MAP_POPULATE` | "Populate (prefault) page tables for a mapping." | "The `mmap()` call doesn't fail if the mapping cannot be populated", so success proves nothing |
| `MADV_POPULATE_WRITE` (Linux 5.14) | Faults in every page "just as if manually writing" to it, returns an error on failure, and can be applied to part of an existing mapping | It does not lock: populated pages can still be reclaimed later |
| Touching one byte per page | Works on any memory, including a `Vec` and the stack, on any kernel | Needs a store the compiler cannot remove; the example uses `write_volatile` |
| `mlock(addr, len)` | Locks the pages of the range into RAM; all pages in the range are resident when the call returns | Limited by `RLIMIT_MEMLOCK` unless the process has `CAP_IPC_LOCK` |
| `MAP_LOCKED` | Tries to populate and lock, but "the `mmap()` call doesn't fail with `ENOMEM` if this fails. Therefore major faults might happen later on" | The man page says to use `mmap()` plus `mlock()` when major faults are not acceptable |
| `mlockall(MCL_CURRENT)` | Locks everything mapped now: code, data, stack, shared libraries, mappings | |
| `mlockall(MCL_FUTURE)` | Locks everything mapped later too | Later `mmap`, `brk`-based `malloc` and stack growth can then fail when the limit is reached; stack growth failure is a `SIGSEGV` |
| `MCL_ONFAULT` (Linux 4.4) | Locks pages as they are faulted in, without populating | Leaves the first-touch faults in place |

Order of operations at start-up that follows from the table:

1. Create threads, load configuration, build every table, pool and arena.
2. Populate and pre-fault the memory the hot path will use, on the thread that will use it
   (see NUMA below).
3. Pre-fault the stack of each hot thread. `mlock(2)` describes how: call a function with a
   large enough local array and write to it, so that the stack pages exist before the critical
   section.
4. `mlockall(MCL_CURRENT | MCL_FUTURE)` and check the result. The user has to arrange the limit:
   `RLIMIT_MEMLOCK` (`LimitMEMLOCK=` in a systemd unit, which `systemd.exec(5)` equates with
   `ulimit -l`), or the `CAP_IPC_LOCK` capability.
5. Enter the hot loop. From here on a page fault is a defect: watch `minor-faults` and
   `major-faults` with `perf stat -p <pid>` and expect zero growth on the hot threads.

Notes from `mlock(2)` that bite in practice: memory locks are not inherited by a child of
`fork`, and a `fork` makes every later write in the parent a copy-on-write fault, so a
latency-critical process should not fork after start-up. Locks do not nest: one `munlock` undoes
any number of `mlock` calls on a page.

## Huge pages: the two mechanisms

| | Explicit (hugetlbfs, `MAP_HUGETLB`) | Transparent (THP, `MADV_HUGEPAGE`) |
|---|---|---|
| Who provides them | The administrator reserves a pool: `/proc/sys/vm/nr_hugepages`, or `hugepagesz=` and `hugepages=` on the kernel command line | The kernel, on its own, when it can find contiguous memory |
| Request | `mmap` with `MAP_HUGETLB`; size chosen with `MAP_HUGE_2MB`, `MAP_HUGE_1GB` (Linux 3.8) | `madvise(MADV_HUGEPAGE)` on a region; or system-wide when `enabled` is `always` |
| Failure | The mapping cannot be created or populated when the pool is too small; `MAP_POPULATE` alone does not report it (`mmap(2)`) | Silent: the region stays on normal pages |
| Sizes | Those the CPU and kernel support; the default is `Hugepagesize` in `/proc/meminfo` | The PMD size (2 MiB on x86-64), plus other sizes on recent kernels, each with its own `enabled` file |
| Reserved memory | Taken out of general use: "reserved inside the kernel and cannot be used for other purposes" | None |
| Check | `HugePages_Total`, `HugePages_Free`, `HugePages_Rsvd` in `/proc/meminfo` | `AnonHugePages` in `/proc/<pid>/smaps` and `/proc/meminfo`; `thp_fault_alloc`, `thp_collapse_alloc` in `/proc/vmstat` |

THP settings live in `/sys/kernel/mm/transparent_hugepage/` (kernel document "Transparent
Hugepage Support"):

- `enabled`: `always`, `madvise` (only regions that asked) or `never`.
- `defrag`: what happens when no huge page is free at fault time. With `always`, the faulting
  thread "will stall on allocation failure and directly reclaim pages and compact memory". With
  `madvise`, the same happens only in regions that used `MADV_HUGEPAGE`. With `defer`, the work
  is left to background threads and the fault gets normal pages.
- `khugepaged` scans in the background and replaces runs of normal pages with huge pages later.

What follows for a latency-critical service:

- **Explicit huge pages are the predictable choice**: reserved at boot, mapped and populated at
  start-up, never compacted or collapsed afterwards. The cost is memory set aside whether used
  or not, and an administrator step.
- **THP can stall the thread that faults**, by the `defrag` text above, and `khugepaged` changes
  mappings while the service runs. If THP is used, fault the memory in at start-up so that the
  stalls happen there, and measure the tail latency with THP `always`, `madvise` and `never`.
- **A huge page is all or nothing.** `madvise(2)` gives the example: a 2 MB mapping that only
  ever touches one byte uses 2 MB of physical memory instead of 4 KB. Sparse data structures
  get larger, not faster.
- **Lengths must be multiples of the huge page size** for `MAP_HUGETLB`; `memmap2` documents
  that the mapping fails otherwise.
- **General-purpose allocators have their own THP settings** (`opt.thp` and `opt.metadata_thp`
  in jemalloc's manual). Decide once, at the system level and in the allocator, and record it.

The user changes these settings; they need root and affect the whole machine.

## NUMA: first touch

On a machine with more than one memory node, where a page lives matters: "there is a
performance penalty if remote memory is accessed by a CPU" (kernel documentation, sysctl
`numa_balancing`). The kernel's default policy is local allocation: a page is allocated
on the node of the CPU that triggers the allocation (`set_mempolicy(2)`, `MPOL_DEFAULT` and
`MPOL_LOCAL`), falling back to other nodes when the local one is short. The allocation happens
at the first touch, not at `mmap` or `malloc`. So placement is decided by which thread first
writes the page.

```rust
// Linux. First-touch placement: pin the thread, then let that thread touch its own memory.
use std::io;
use std::thread;

/// Restricts the calling thread to one CPU (`sched_setaffinity(2)` with pid 0).
fn pin_current_thread(cpu: usize) -> io::Result<()> {
    // SAFETY: `cpu_set_t` is a plain bit mask, for which all-zero bytes are a valid value.
    let mut set: libc::cpu_set_t = unsafe { std::mem::zeroed() };
    // SAFETY: `set` is a valid `cpu_set_t`; `CPU_SET` ignores an index beyond its size.
    unsafe { libc::CPU_SET(cpu, &mut set) };
    // SAFETY: `set` is a valid, initialised mask of the size passed. Pid 0 is this thread.
    let result = unsafe { libc::sched_setaffinity(0, size_of::<libc::cpu_set_t>(), &set) };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// The CPU the calling thread is running on right now (`sched_getcpu(3)`).
fn current_cpu() -> io::Result<usize> {
    // SAFETY: `sched_getcpu` has no preconditions.
    let cpu = unsafe { libc::sched_getcpu() };
    usize::try_from(cpu).map_err(|_| io::Error::last_os_error())
}

fn worker(cpu: usize, bytes: usize) -> io::Result<u64> {
    // 1. Pin first. Under the default policy a page is placed on the node of the CPU that
    //    first touches it, so the thread must already be where it will run.
    pin_current_thread(cpu)?;
    assert_eq!(current_cpu()?, cpu);

    // 2. Allocate and touch every page here, on the pinned thread. Memory that the main
    //    thread allocated and zeroed would sit on the main thread's node instead.
    let mut state = vec![0_u8; bytes];
    for first_byte in state.iter_mut().step_by(4096) {
        *first_byte = 1;
    }

    // 3. Only now enter the hot loop; `state` never moves to another thread.
    Ok(state
        .iter()
        .step_by(4096)
        .map(|&byte| u64::from(byte))
        .sum())
}

fn main() -> io::Result<()> {
    let cpus = thread::available_parallelism()?.get().min(2);
    let handles: Vec<_> = (0..cpus)
        .map(|cpu| thread::spawn(move || worker(cpu, 1 << 20)))
        .collect();
    for handle in handles {
        let touched_pages = handle.join().expect("the worker does not panic")?;
        assert_eq!(touched_pages, 256);
    }
    Ok(())
}
```

Rules that follow:

- **Pin, then allocate, then touch**, all on the thread that will use the memory. A buffer
  zeroed by the main thread and handed to a worker lives on the main thread's node.
- **`vec![0; n]` is not a touch.** The zeros can come from pages that are not yet backed. Write
  to each page.
- **Recycled memory keeps its node.** A block that a general-purpose allocator hands out may
  have been touched and freed earlier by another thread. Memory that must be node-local should
  come from a fresh mapping, or from a per-thread arena or pool that is never shared.
- **A migrated thread leaves its memory behind.** Without pinning, the scheduler may move a
  thread to another node. Automatic NUMA balancing (sysctl `kernel.numa_balancing`) can then
  move the pages after it, and it works "by periodically unmapping pages and later trapping a
  page fault": faults on the hot path. Pin the hot threads, and consider turning balancing off
  for a pinned service; that is a system setting for the user to change.
- **Verify, do not assume.** `/proc/<pid>/numa_maps` shows, per mapping, the policy in effect and
  how many pages sit on each node (`numa(7)`). `numastat -p <pid>` summarises it per node, and
  the system-wide `numa_miss` and `other_node` counters count allocations that landed off-node
  (`numastat(8)`). `numactl --hardware` prints the topology.
- **Whole-process placement needs no code**: the user starts the service under
  `numactl --cpunodebind=<node> --membind=<node>` (`numactl(8)`). `--membind` is strict: when the
  node is full the allocation fails instead of going elsewhere. `--preferred=<node>` falls back.
- **The device counts too.** For a network-bound hot thread, the node to choose is the one the
  network card is attached to: `/sys/bus/pci/devices/<address>/numa_node` holds the node of a
  PCI device, or -1 when it is unknown (kernel ABI document `sysfs-bus-pci`).

Explicit per-range policy is `mbind(2)` and per-thread policy is `set_mempolicy(2)`. Rust
support on 2026-11-26:

| Option | Status |
|---|---|
| `libc` 0.2.191 | No `mbind` or `set_mempolicy` functions; `libc::syscall(libc::SYS_mbind, ..)` works and is fully manual. The man pages say the C wrappers come from libnuma (`-lnuma`), not from glibc |
| `hwlocality` | "Rust bindings for the hwloc library". Only pre-releases exist: 1.0.0-alpha.13, 2026-09-30 |
| `hwloc2` | 2.2.0, last release 2020-05-22 |
| `libnuma-sys` | 0.0.9, last release 2018-03-30 |
| `core_affinity` | 0.8.3, 2025-03-01: thread pinning only (`get_core_ids`, `set_for_current`), no memory policy |

None of the NUMA policy crates is both stable and recently released. Prefer first touch with
pinned threads, verified through `numa_maps`; it needs no NUMA crate. Use `mbind` through
`libc::syscall` or libnuma only where first touch cannot express the placement, and wrap it in
one small reviewed module.

## Other platforms

`memmap2` documents that `huge()` and `populate()` have no effect on Windows and that `advise`
and `lock` are Unix-only. Nothing in this file was verified on Windows or macOS; treat the
low-latency memory set-up described here as Linux-specific.
