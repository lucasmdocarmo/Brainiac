# Log: skill `cpp-lock-free-concurrency` (new)

Written 2026-11-26. Files: `kit/.claude/skills/cpp-lock-free-concurrency/SKILL.md`, `NOTICE.md` and
nine files under `references/`. Scope: master guideline item 26 and Part IV section B.

## 1. What was compiled, where, with what result

Service: Compiler Explorer (godbolt.org API). Compilers: GCC 16.2 (`g162`, libstdc++ 16), Clang
23.1 (`clang2310`, libstdc++ 15 by default; libc++ 23 with `-stdlib=libc++` where noted), MSVC
19.51 (`vcpp_v19_51_VS18_6_x64`, compile only: the service does not run MSVC programs), and for
instruction checks ARM64 GCC 16.2 (`arm64g1620`, compile only). The host that runs programs has two
hardware threads, x86-64.

Flags: `-std=c++NN -O2 -Wall -Wextra -Wpedantic -Werror -pthread`; ThreadSanitizer runs with
`-std=c++NN -O1 -g -Wall -Wextra -Wpedantic -Werror -pthread -fsanitize=thread`; MSVC
`/std:c++NN /W4 /WX /permissive- /EHsc` (`c++latest` above C++20).

Every program has a `main` that checks an invariant and returns non-zero on failure. "ok" below
means: compiled without diagnostics, exit code 0. "TSan ok" means exit code 0 and no report.

| Program (file it is published in) | Std | GCC run | GCC TSan | Clang run | Clang TSan | MSVC compile | Other |
|---|---|---|---|---|---|---|---|
| publication and store buffering (`memory-model.md`) | 17 | ok | ok | ok | ok | ok | |
| compare-exchange weak and strong (`memory-model.md`) | 17 | ok | ok | ok | ok | ok | |
| `atomic_ref` histogram (`memory-model.md`) | 20 | ok | ok | ok | ok | ok | libc++ 23: ok |
| `wait`/`notify` (`memory-model.md`) | 20 | ok | ok | ok | ok | ok | libc++ 23: ok |
| SPSC ring (`queues.md`) | 17 | ok | ok | ok | ok | ok | ARM64 GCC: compiles |
| Vyukov MPSC (`queues.md`) | 17 | ok | ok | ok | ok | ok | |
| Vyukov bounded MPMC (`queues.md`) | 17 | ok | ok | ok | ok | ok | ARM64 GCC: compiles |
| Disruptor (`queues.md`) | 17 | ok | ok | ok | ok | ok | |
| seqlock with fences (`seqlock-spinlock-rcu.md`) | 17 | ok | ok with `-Wno-error=tsan` (GCC rejects fences under TSan with `-Werror`) | ok | ok | ok | ARM64 GCC: compiles |
| seqlock without fences (described in the text as a three-line change; not printed) | 17 | ok | ok | ok | ok | ok | |
| spinlock (`seqlock-spinlock-rcu.md`) | 17 | ok | ok | ok | ok | ok | ARM64 GCC: compiles, emits `yield` |
| spin-then-wait lock (`seqlock-spinlock-rcu.md`) | 20 | ok | ok | ok | ok | ok | |
| tagged index free list (`reclamation.md`) | 17 | ok | ok | ok | ok | ok | |
| hazard-pointer domain and stack (`reclamation.md`) | 17 | ok | ok | ok | ok | ok | |
| epoch domain and stack (`reclamation.md`) | 17 | ok | ok | ok | ok | ok | |
| `atomic<shared_ptr>` stack (`reclamation.md`) | 20 | ok | ok | ok | ok | ok | libc++ 23: does not compile (no `atomic<shared_ptr>`); stated in the text |
| false sharing (`false-sharing.md`) | 17 | ok | ok | ok | ok | ok | |
| mutexes, `shared_mutex`, hierarchy (`mutexes-and-contention.md`) | 17 | ok | ok | ok | ok | ok | |
| priority-inheritance mutex (`mutexes-and-contention.md`) | 17 | ok | ok | ok | ok | not applicable (POSIX) | |
| stress-test shape (`verification.md`) | 20 | ok | ok | ok | ok | ok | libc++ 23: ok |
| Boost.Lockfree 1.92 and moodycamel 1.0.5 (`libraries.md`) | 17 | ok | TSan reports a race inside `boost::lockfree::queue`; stated in the text | ok | same report | not compiled | libraries `boost` 1.92.0, `concurrentqueue` 1.0.5 |

21 programs. After the files were written, every `cpp` block of every reference file was compiled
again from the published text with the kit's `run-md.js` on the three compilers: 20 blocks, 0
failures other than the two expected ones (the POSIX mutex on MSVC; the library example, which
needs the Compiler Explorer library ids and was compiled with the task's own script instead).

Observations made by compiling, used as facts in the text:

- Instructions for each `memory_order` on x86-64 and AArch64 (GCC 16.2 `-O2`), including the
  outline-atomics helper calls, `casal`/`ldadd` with `-march=armv8.1-a`, the `ldaxr`/`stlxr` loop for
  strong and the loop-free pair for weak with `-mno-outline-atomics`, `xchg` for a `seq_cst` store,
  `lock or` and `dmb ish` for a `seq_cst` fence.
- `std::hardware_destructive_interference_size`: 64 on x86-64 (GCC, Clang with libstdc++ and
  libc++), 256 on AArch64 GCC; constructive 64 on all. The full `-Winterference-size` diagnostic of
  GCC 16.2 for a use in an included header; no warning from Clang.
- `std::atomic<struct{void*; uint64_t}>`: not lock-free on GCC 16.2 x86-64 with or without
  `-mcx16`; lock-free on Clang 23.1 with `-mcx16`; link failure on Clang without it.
- `__cpp_lib_hazard_pointer` and `__cpp_lib_rcu` undefined and no `<hazard_pointer>` or `<rcu>`
  header in C++26 mode on GCC 16.2, Clang 23.1 with libc++ 23 and MSVC 19.51.
  `__cpp_lib_atomic_min_max` defined on libstdc++ 16 only. `__cpp_lib_atomic_shared_ptr` defined on
  libstdc++ and MSVC, not on libc++ 23; `is_always_lock_free` false on libstdc++.
- GCC's `'atomic_thread_fence' is not supported with '-fsanitize=thread' [-Wtsan]`.
- The SPSC ring with its publishing store changed to `relaxed` is reported by ThreadSanitizer on
  GCC and Clang.

## 2. What was not compiled, and why

- The liburcu reader/updater sketch: liburcu is not on Compiler Explorer. Each call was checked
  against the project's README and `include/urcu/map/urcu-memb.h`.
- The Relacy test sketch: Relacy is not on Compiler Explorer. Names follow
  `example/stack/stack.cpp` and `relacy/relacy.hpp` in its repository; the text says to check the
  vendored revision.
- The `std::hazard_pointer` sketch: no standard library ships the header. Names are from the
  cppreference synopsis of `<hazard_pointer>`.
- No usage example for Folly, rigtorp, `readerwriterqueue`, libcds or the Disruptor ports: not on
  Compiler Explorer. Their API names are quoted from their headers and READMEs.
- Nothing was run on AArch64 or on MSVC; the text says so where it matters.
- The `perf`, `strace` and bcc commands were not run (no Linux machine here). Every option was
  checked against the tool's manual page or source.

## 3. Sources fetched (2026-11-26)

- **`memory-model.md`**: eel.is/c++draft `intro.races`, `intro.progress`, `atomics.order`,
  `atomics.fences`, `atomics.lockfree`, `atomics.types.operations`, `atomics.ref.generic`,
  `depr.atomics.order`; cppreference `atomic/memory_order`, `atomic/atomic/compare_exchange`,
  `atomic/atomic_ref`, `memory/shared_ptr/atomic2`, `atomic/atomic/wait`, `atomic/atomic_flag`,
  `atomic/atomic/is_always_lock_free`; GCC manual "AArch64 Options"; an HTML mirror of Intel SDM
  volume 3 section 8.2.2 (intel.com refused automated fetches); the x86-TSO paper and the ARM/POWER
  tutorial (author copies).
- **`progress-guarantees.md`**: Herlihy 1991 (author's PDF, quotes and Figure 1 checked);
  Herlihy, Luchangco, Moir 2003 (author's PDF); Elsevier page of the second edition of "The Art of
  Multiprocessor Programming"; Crossref records; eel.is `intro.progress`.
- **`queues.md`**: Vyukov's two pages at sites.google.com/site/1024cores (the 1024cores.net host
  redirected to an unrelated site); the LMAX paper and user guide at lmax-exchange.github.io.
- **`seqlock-spinlock-rcu.md`**: Boehm 2012 (archived HP Labs report); docs.kernel.org
  `locking/seqlock`, `RCU/whatisRCU`; `include/linux/seqlock.h` and `tools/memory-model/README` on
  kernel master; GCC manual and GCC 11 notes for `-Wtsan`; felixcloutier.com mirror of the SDM entry
  for `PAUSE`; ACLE specification (`__yield`); Rust `library/core/src/hint.rs`; Drepper's paper;
  liburcu README, ChangeLog, `doc/`, `urcu/map/urcu-memb.h`; cppreference `header/rcu`,
  `header/hazard_pointer`.
- **`reclamation.md`**: Michael 2004 (archived author copy), Michael and Scott 1996, Treiber 1986
  (archived IBM record), Fraser 2004 (Cambridge technical report page), Hart et al. 2007 (Crossref);
  Boost.Lockfree documentation.
- **`false-sharing.md`**: perf-c2c(1) on man7.org and in the kernel tree (and the v6.0/v6.1 tags for
  AMD IBS support); Joe Mario's blog post; cppreference
  `thread/hardware_destructive_interference_size`.
- **`mutexes-and-contention.md`**: futex(7), futex(2) and the `FUTEX_WAIT` / `FUTEX_LOCK_PI` pages;
  docs.kernel.org `locking/pi-futex`; POSIX `pthread_mutexattr_getprotocol`; glibc manual "POSIX
  Thread Tunables"; perf-stat, perf-trace, perf-sched, perf-lock, perf-bench documentation in the
  kernel tree; `tools/perf/builtin-lock.c`; strace(1); Brendan Gregg's off-CPU page; bcc
  `offcputime` and `offwaketime` documentation; cppreference `thread/scoped_lock`,
  `thread/shared_mutex`; Clang "Thread Safety Analysis".
- **`libraries.md`**: GitHub API and raw files of facebook/folly, boostorg/lockfree, boost.org
  documentation and 1.92 release notes, cameron314/concurrentqueue and /readerwriterqueue,
  rigtorp/SPSCQueue and /MPMCQueue, khizmax/libcds, urcu/userspace-rcu, LMAX-Exchange/disruptor,
  Abc-Arbitrage/Disruptor-cpp, lewissbaker/disruptorplus, fsaintjacques/disruptor--; Compiler
  Explorer's library list.
- **`verification.md`**: clang.llvm.org ThreadSanitizer documentation; google/sanitizers wiki;
  GenMC site, manual and changelog; dvyukov/relacy; plrg.ics.uci.edu pages for CDSChecker and
  C11Tester; herd/herdtools7; the CppMem page.

## 4. Errors found in the inputs

Skill pack (`low-level-dev-skills`):

- `memory-model/references/cpp-memory-ordering.md`: "On ARM, every Acquire needs a `dmb ish`
  barrier." Wrong for AArch64: GCC 16.2 emits `ldar` for an acquire load and `stlr` for a release
  store; `dmb ish` is what a `seq_cst` fence compiles to.
- Same file: "failure ordering must not be stronger than success ordering". Removed in C++17; the
  current precondition is only that the failure order is `relaxed`, `acquire` or `seq_cst`.
- Same file, lock-free stack `pop`: reads `node->next` of a node another thread may already have
  deleted and has the ABA problem; the comment mentions it, the code is still presented as a
  pattern. Its failure order `acquire` on a loop that dereferences is right; the delete is not.
- `memory-model/SKILL.md`: the spinlock has no pause and spins on `test_and_set` (every attempt
  takes the line exclusive); "Lock-free queue multiple producers/consumers: SeqCst (safest to
  start)" gives no way to reason about it; the publication example reads an undeclared `data`.
- `kernel-concurrency/SKILL.md`: refers to `INIT_COMPLETION`; not checked further and not used
  (completions are outside this skill's scope).
- `concurrency-debugging/SKILL.md`: `clang -fsanitize=thread ... main.c` examples are C; fine, but
  the "double-checked locking: use `std::once_flag`" row mixes languages. Not used.

Books:

- "C++ Ultra-Low Latency: Multithreading and Low-Level Optimizations" (Spuler): presents
  `hardware_destructive_interference_size()` and `hardware_constructive_interference_size()` as
  functions; they are constants. Lists "Some AMD and other CPUs -- 256 bytes" for the cache line
  without a source; not used.
- "C++ Low Latency: Multithreading and Hotpath Optimizations" (Spuler):
  `assert(std::atomic<int>::is_lock_free());` does not compile: `is_lock_free` is a non-static
  member. The static form is `is_always_lock_free` (C++17).
- "Modern C++ Concurrency and Parallel Programming" (Alheraki): defines wait-free as every thread
  completing "in a finite number of steps" and then describes it as "bounded"; Herlihy's definition
  is finite, bounded wait-freedom is a stronger property. The skill uses Herlihy's wording.

Brief and baseline:

- The task named `www.1024cores.net` as the source for Vyukov's algorithms; that host now redirects
  to an unrelated site. The pages are cited at their sites.google.com address.
- `folly::ProducerConsumerQueue` is often described (including in older Folly documentation) as
  holding `size - 1` elements; the current header uses the whole power-of-two capacity.
- `rigtorp::SPSCQueue` 2.x and `rigtorp::MPMCQueue` now require C++20.
- Nothing in the two existing kit files this skill builds on
  (`low-latency-hpc-engineering/references/lock-free-and-memory-model.md`,
  `advanced-cpp-engineering/references/concurrency-memory-model.md`) was found wrong. One addition
  to what they say: their seqlock uses `std::atomic_thread_fence`, which GCC rejects under
  `-fsanitize=thread -Werror` (`-Wtsan`); this skill states that and gives a fence-free variant.

## 5. Left unconfirmed, and how the text handles it

- The section number of "progress conditions" in the second edition of Herlihy and Shavit's book:
  the publisher's and readers' sites refused automated access. The text cites chapter 3 by its
  confirmed title and takes the definitions from Herlihy 1991, Herlihy, Luchangco and Moir 2003 and
  the C++ draft.
- Whether MSVC's `std::atomic<std::shared_ptr>` is lock-free: the service does not run MSVC
  programs. The text says it was not determined.
- Intel's statement of the `PAUSE` duration on Skylake was reachable only as a quotation, so the
  skill gives no figure and points to the existing kit file that cites uops.info.
- That ThreadSanitizer executes with the host's memory ordering is stated as a consequence of how a
  dynamic tool works; no fetched page says it in one sentence. The neighbouring statements (finds
  only races that happen at run time; `force_seq_cst_atomics`) are quoted from the documentation.
- T. E. Anderson's 1990 paper is listed as further reading only; its content was not fetched.

## 6. For the coordinator

- `THIRD-PARTY-NOTICES.md`: nothing was imported. If the kit lists consulted sources there, add the
  four books and the skill pack named in this skill's `NOTICE.md`.
- `README.md`, `CHANGELOG.md`, `docs/roadmap.md`, the version files: add the new skill.
- `eng/check-kit.sh` passes for this skill; on 2026-11-26 its only finding was another skill folder
  still being written.
- Consider a pointer from the two existing concurrency reference files to this skill; they were not
  edited.

## Final revision (2026-11-30)

A second, independent review of every file of the skill, start to end, with each proof sketch and
each `memory_order` re-derived from the working draft rather than from the text.

### Changes, with the source that settles each

| File | Was | Now | Source |
|---|---|---|---|
| `references/queues.md`, MPSC "Orders" | "The `acq_rel` on the exchange is conservative ... the argument above does not depend on it; it is kept because on x86-64 the instruction is the same" | the exchange **must** be `acq_rel`: the reset `node->next = nullptr` at the top of `push` and the next producer's step-2 store to the same `next` are two writes by different threads; only the release half of one exchange and the acquire half of the next order them (write-write coherence), otherwise the reset can land last and cut the list. On AArch64 a `relaxed` exchange (`swp`, or an `ldxr`/`stxr` loop) lets the earlier plain-order store be reordered after it. Rule 1 of the proof now states this, and the code comment says why | eel.is/c++draft [intro.races] paragraph 11 (write-write coherence), [atomics.order] paragraph 2; Vyukov's page uses a full-barrier `XCHG` for this step |
| `references/memory-model.md`, table of orders | `acq_rel`: "On a plain load it acts as acquire, on a plain store as release" (contradicted the next paragraph) | "Both: the operation is an acquire and a release operation. `load` and `store` do not accept it" | [atomics.types.operations]: preconditions of `load` (relaxed, acquire, seq_cst) and `store` (relaxed, release, seq_cst) |
| `references/memory-model.md`, fences | fences "order atomic operations only and do nothing for plain accesses" (wrong: fence-fence synchronization orders plain accesses) | a release fence plus an atomic store, read by an atomic load followed by an acquire fence, makes the fences synchronize, and plain accesses before the first happen before plain accesses after the second; a fence alone orders nothing between threads | [atomics.fences] paragraphs 2 to 4 |
| `references/memory-model.md`, compare-exchange | "machines that implement the operation with load-linked and store-conditional" | "load-locked/store-conditional machines", the draft's wording | [atomics.types.operations], note on spurious failure |
| `references/memory-model.md`, section 8 | free functions "deprecated since C++20"; MSVC lock-freedom "not printed because Compiler Explorer does not run MSVC programs" | deprecated in C++20 and removed in the C++26 draft; MSVC 19.51: not lock-free, shown by a `static_assert(!std::atomic<std::shared_ptr<int>>::is_always_lock_free)` that compiles | cppreference `memory/shared_ptr/atomic` ("removed in C++26"); compiled on Compiler Explorer 2026-11-30 |
| `references/memory-model.md`, section 9 table | one `fetch_add` row showing the `relaxed` helper without saying so | separate `relaxed` and `seq_cst` rows (`__aarch64_ldadd8_relax`/`ldadd`, `__aarch64_ldadd8_acq_rel`/`ldaddal`); compare-exchange row labelled `seq_cst` | GCC 16.2 `-O2` output for x86-64 and AArch64 (default, `-march=armv8.1-a`, `-mno-outline-atomics`), regenerated 2026-11-30 |
| `references/queues.md`, bounded MPMC | `static_cast<std::ptrdiff_t>(sequence - position)` in a C++17 program with no note; "64-bit counters" | comment: the conversion is modular since C++20 and implementation-defined in C++17, where GCC documents the modular result and Clang and MSVC give it; "`std::size_t` counters (64 bits on a 64-bit target)", wrap "while one thread is suspended" | [conv.integral]; GCC manual "Integers implementation"; Microsoft "Standard conversions" (its example converts 65533 to -3) |
| `references/queues.md`, Disruptor | `static ... disruptor; // static: too large for a stack frame` (16 KiB is not too large) | "static: the consumer lambdas use it without a capture" | the code: the lambdas capture nothing named `disruptor` |
| `references/reclamation.md`, tagged free list, rule 4 | publication argued only for a head written by a `push` | also covers a head written by a `pop` (whose CAS is only `acquire`): every write to `head_` after construction is a read-modify-write, so it continues the release sequence of the `push` | [intro.races] paragraph 5 (release sequence) |
| `references/reclamation.md`, epoch `try_advance` | result of `compare_exchange_strong` discarded silently | comment: a failure means another thread advanced the epoch | `.claude/rules/error-handling.md` (no unexplained ignored result) |
| `references/reclamation.md`, section 6 | lock-freedom stated for libstdc++ only | also not lock-free on MSVC 19.51 | the `static_assert` above |
| `references/seqlock-spinlock-rcu.md` | `T value;` in `Seqlock::load` | `T value{};` | `.claude/rules/coding-style.md` (ES.20) |
| `references/seqlock-spinlock-rcu.md`, section 3 | "This is what a good mutex does internally" | glibc's adaptive type does this; its default type, which `std::mutex` uses, does not spin | glibc manual, "POSIX Thread Tunables" (`glibc.pthread.mutex_spin_count` applies to `PTHREAD_MUTEX_ADAPTIVE_NP`) |
| `references/seqlock-spinlock-rcu.md`, pause | duration pointer to `advanced-cpp-engineering` | pointer to the per-core table in `cpp-computer-architecture/references/reading-assembly.md` section 7 | that table re-checked against uops.info (`PAUSE`: 9.25 Haswell, 141.9 Skylake, 65 Zen 2 to Zen 5) |
| `references/progress-guarantees.md` | "A lock-free algorithm is by definition not fair to individual threads" (wrong: wait-free algorithms are lock-free) | lock-freedom alone does not give fairness; wait-freedom rules starvation out | Herlihy 1991 definitions |
| `references/false-sharing.md` | the quoted `-Winterference-size` diagnostic lacked one of its notes | the note "the default value for the current CPU tuning is 64 bytes" added; re-checked date | GCC 16.2 output 2026-11-30 (header simulated with line markers); Clang 23.1: no warning; AArch64 GCC: 256/64 |
| `references/mutexes-and-contention.md`, `perf lock` | "`perf lock record` and `report` use the older lock tracepoints, which exist only with `CONFIG_LOCKDEP` and `CONFIG_LOCK_STAT`" | `perf lock report` needs them; without them `perf lock record` records the contention tracepoints, which `perf lock contention` (without `-b`) reads | `tools/perf/builtin-lock.c` (`__cmd_record` fallback), master 2026-11-30 |
| `references/mutexes-and-contention.md`, PI mutex | results of `pthread_mutexattr_destroy`, `pthread_mutex_destroy` and `pthread_mutex_unlock` ignored | each checked with an `assert` that names the caller bug it indicates | `.claude/rules/error-handling.md` |
| `references/verification.md` | fences: GCC only | adds that LLVM's run-time also does not model fences (`OpFence::Atomic` is a FIXME that issues `__sync_synchronize()`) | `compiler-rt/lib/tsan/rtl/tsan_interface_atomic.cpp`, main, 2026-11-30 |
| `references/verification.md`, checklist item 7 | "any value ever stored and not yet overwritten in the modification order as seen by this thread" (garbled) | any value coherence allows: not earlier than the last one this thread read or wrote, or than one whose store happens before the load | [intro.races] paragraphs 11 to 14 |
| `references/verification.md`, item 8 | "weakening them gains nothing there" | "changes no instruction there" (compiler reordering freedom still differs) | GCC 16.2 output |
| `references/verification.md`, model checkers | Relacy "last commit September 2026"; herd7 commit 2026-11-25 | 2026-11-27 and 2026-11-30 | github.com Atom feeds, 2026-11-30 |
| `references/libraries.md` | Folly `v2026.11.23.00`, commit 2026-11-26; moodycamel commits 2026-10-26 and 2026-11-07 | `v2026.11.30.00`, commit 2026-11-30; both moodycamel repositories 2026-11-28; a line saying when the table was re-checked | GitHub API and Atom feeds, 2026-11-30 |
| `SKILL.md` | `atomic<shared_ptr>` "not lock-free in libstdc++ 16" | "in libstdc++ 16 or the MSVC STL (19.51)"; re-check date added | as above |
| `SKILL.md`, introduction | machine-level tuning pointed only to `low-latency-hpc-engineering` | also points to `cpp-os-kernel-tuning` and `cpp-computer-architecture`, which now exist | the files exist (`eng/check-kit.sh`) |

### Re-verified and found correct (no change)

- Every proof sketch: SPSC ring (both cached indices are lower bounds; no slot race), Vyukov MPSC
  (rule 3: the consumer may free a node because the producer's step-2 store happens before the
  consumer's acquire read and nothing touches the node afterwards; rule 4: the stub is pushed only
  when the list is a single node), bounded MPMC (relaxed position counters are enough; all
  happens-before edges go through the cell's `sequence`; matches Vyukov's orders), Disruptor,
  seqlock with fences and without (both directions of the argument), spin-then-wait lock (no lost
  wake-up), hazard pointers (the order S argument, including that the scan cannot read an earlier
  `release` clear: it happens before the announcement), epochs (the advance to `a + 2` is impossible
  while pinned at `a`).
- Standard wording: [intro.races] (conflict, potentially concurrent, coherence at paragraphs 11 to
  14, release sequence), [atomics.order] (S at paragraph 4, note 3), [depr.atomics.order] (consume),
  [atomics.fences] (paragraph 2 now also excludes Y being an atomic modify-write operation; the
  seqlock's Y is a load, so nothing changes), [atomics.lockfree] (a signed integral specialization
  and its unsigned counterpart always lock-free on hosted), [saferecl.rcu.domain] (Cpp17Lockable with
  `try_lock`; `rcu_synchronize`, `rcu_barrier`, `rcu_retire`).
- Instructions per order on x86-64 (`xchg` for a `seq_cst` store, `lock or` for the `seq_cst`
  fence) and AArch64 (outline atomics, LSE forms, strong CAS loop against weak single attempt).
- Library and tool status: `__cpp_lib_atomic_min_max` (libstdc++ 16 yes; libc++ 23 and MSVC 19.51
  no), `__cpp_lib_rcu` and `__cpp_lib_hazard_pointer` absent everywhere, `atomic<shared_ptr>` absent
  in libc++ 23, 16-byte atomic not lock-free on GCC 16.2 with or without `-mcx16` and lock-free on
  Clang 23.1 with it; GCC 11 introduced `-Wtsan`; Clang's TSan page (5x to 15x, `history_size` 0 to
  7, `force_seq_cst_atomics`); `detect_deadlocks` defaults to true (`sanitizer_flags.inc`); futex(7)
  quotation; `FUTEX_LOCK_PI` inheritance by policy; perf-c2c options and platform support; Rust
  `spin_loop` uses `isb` on AArch64; kernel `seqlock.h` KCSAN calls and documentation quotations;
  liburcu 0.15.7 (2026-09-11), C99 and C++11 requirements, signal flavour removed in 0.15.0, flavour
  descriptions; Boost 1.92 is the last Boost.Lockfree release for C++14 and its notes on the two
  Vyukov queues; Boost's 48-bit tagged-pointer rationale; Folly `ProducerConsumerQueue` full
  capacity and `MPMCQueue` "isn't lock-free"; moodycamel "not linearizable"; rigtorp, libcds,
  Disruptor ports, GenMC 0.20.0 (2026-10-31, LLVM 19 to 22, `-sc -tso -ra -rc11 -imm`, C11 and
  pthreads API), Relacy README (GCC 11 to 14, Clang 18 to 21), C11Tester (2022-09-21); Fraser's
  thesis section 5.2.3 is "Epoch-based reclamation".

### Compiled and run (2026-11-30)

All 20 `cpp` blocks of the reference files, extracted from the published text:

- GCC 16.2 and Clang 23.1, `-O2 -Wall -Wextra -Wpedantic -Werror -pthread`, run: all pass.
- ThreadSanitizer (`-O1 -g -fsanitize=thread`) on GCC 16.2 and Clang 23.1, run: no report for any
  program of this skill. The seqlock with fences needs `-Wno-error=tsan` on GCC (stated in the
  text) and then runs clean (`consistent=1`).
- MSVC 19.51 (`/W4 /WX /permissive- /EHsc`): all compile except the POSIX priority-inheritance
  mutex (expected). Compiler Explorer now **runs** MSVC programs; the 18 programs with a `main`
  that are not POSIX-only ran on MSVC and exited 0. (Section 1 above says the service does not run
  MSVC programs; that was true of this log's first pass only.)
- AArch64 GCC 16.2: the queues and the seqlock/spinlock file compile.
- Clang 23.1 with libc++ 23: `memory-model.md` and `verification.md` compile and run.
- `libraries.md` with Boost 1.92.0 and concurrentqueue 1.0.5: runs on GCC and Clang; under TSan
  both report the documented race inside `boost::lockfree::queue` (a free-list `tagged_ptr` written
  while another thread reads it); the GCC `-Wtsan` warning comes from moodycamel's `dequeue`, as
  the text says.

### Left open

Nothing stated as fact is unconfirmed. The items of section 5 are settled: MSVC's
`atomic<shared_ptr>` is not lock-free (compile-time check); the `PAUSE` duration now points to a
sourced per-core table.

### For the coordinator: disagreements outside this skill

- `docs/reviews/shared-cpp-references.md` line 18 and this log's section 1 say Compiler Explorer
  does not run MSVC programs; it does (a program returning 3 came back with `execResult.code` 3 on
  `vcpp_v19_51_VS18_6_x64`, 2026-11-30).
- `kit/.claude/skills/cpp-design-architecture/references/boost-in-modern-code.md` lines 80 and 82
  put `q.push(...)` and `q.pop(out)` inside `assert(...)`: with `NDEBUG` the calls disappear.
