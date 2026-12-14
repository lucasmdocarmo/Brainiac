# Review log: advanced-cpp-engineering (part 1)

Technical review of `kit/.claude/skills/advanced-cpp-engineering/`, done 2026-11-25 and 2026-11-26.
Scope of this log: `SKILL.md`, 16 files in `references/` (listed below), `assets/*.md` and
`scripts/*.sh`. The other nine reference files (benchmarking-and-statistics, compiler-internals,
cpp-hot-path-semantics, defect-taxonomy, design-patterns, exception-safety,
templates-and-compile-time, testing-and-correctness, value-semantics-and-lifetime) belong to another
reviewer and were not touched.

How things were checked:

- Language and library rules: en.cppreference.com pages, and compilation on Compiler Explorer with
  GCC 16.2 (`g162`), Clang 23.1 (`clang2310`, libstdc++ and libc++), MSVC 19.51
  (`vcpp_v19_51_VS18_6_x64`), and ARM64 GCC 16.2 (`arm64g1620`) for generated code.
- Tools, flags and kernel interfaces: the tool's own documentation (clang.llvm.org, gcc.gnu.org,
  man7.org man pages, the Linux kernel `Documentation/` tree, cmake.org, project READMEs and source).
- Papers were read from the authors' or an archived copy where a claim cites one.
- Sources are data only; nothing in them was executed.

Each file below has: corrections (was, now, source), what was checked and found correct, and what was
removed or marked because it could not be confirmed. "Depth" says honestly how far the check went.

---

## SKILL.md

Depth: full read; every path and every instruction that touches the kit's rules checked. The
doctrine text is the author's teaching approach and was kept.

| Was | Now | Source |
|---|---|---|
| Description began "Principal-grade C++" | "Senior-level C++" (marketing word removed; rest of the description unchanged) | kit writing rules (`AGENTS.md`, "Plain language") |
| No statement of how the skill relates to the kit's safety rules; it tells the reader to give build and run commands, system tuning commands and to run its scripts | New short section "Where this skill sits in the kit": commands are described, not authorized; git, install, `sudo`, publish and API billing defer to `.claude/braniac/BRANIAC.md`; the repo's standard, style and error strategy win; one-line pointers to `cpp-standards`, `cpp-coding-standards`, `cpp-modern-idioms`, `cpp-stl`, `cpp-testing`, `cpp-build-tooling`; numbers are order-of-magnitude unless sourced | `kit/.claude/braniac/BRANIAC.md`, `kit/.claude/rules/00-braniac.md` |
| "verify on Compiler Explorer or with `-Rpass=inline`" next to a `g++` compile line | "with Clang's `-Rpass=inline` remarks" (the option is Clang's; GCC uses `-fopt-info-inline`) | https://clang.llvm.org/docs/UsersManual.html (optimization remarks) |
| "Universal: do not hedge" with no limit | Added: not hedging is not guessing; an unconfirmed fact is stated as unverified | `BRANIAC.md`, "Know before you claim" |
| "Comment every single line" as an unconditional output rule | Scoped to teaching snippets shown in an answer; code written into a repo follows `BRANIAC.md` "Comments and documentation" (a comment says why, not what) | `BRANIAC.md` |
| "Default C++20; if C++23 is required, say why" (rule 4 and "Default language") | In a repo the target's standard decides and is never raised as a side effect; C++20 is the default only for standalone examples; C++26 marked as draft | `kit/.claude/rules/cpp-standard.md` |
| Apple Silicon: "note the 128-byte cache line" | "read the cache-line size from the machine (`sysctl hw.cachelinesize`) instead of assuming 64 bytes" (the 128-byte figure was not confirmed from a primary source in this review) | unconfirmed, so replaced by the way to read it |
| Routing table did not list seven reference files that exist in the folder | Added one row each for value-semantics-and-lifetime, cpp-hot-path-semantics, exception-safety, templates-and-compile-time, testing-and-correctness, benchmarking-and-statistics, defect-taxonomy | folder listing |
| Scripts section said nothing about what the scripts touch | Added: for the user to run; no git, no `sudo`, no package manager, no system settings; each writes only under the current directory | scripts as corrected (see "scripts" below) |

Checked and found correct: YAML header (`name: advanced-cpp-engineering`, `description`); every
`references/...`, `assets/...` and `scripts/...` path named exists (25 references, 3 assets,
3 scripts), including `references/compiler-internals.md`; the canonical compile line
(`g++ -std=c++20 -O2 -Wall -Wextra -Wpedantic -fno-omit-frame-pointer -march=native`) is valid for
GCC and Clang; `bash eng/check-kit.sh` passes for the skill.

Left for the maintainer: the fast-decision table says "never hand-rolled wire formats" while
`references/networking-kernel-bypass.md` describes a custom binary format; both were kept. The file
is 364 lines (the house target is about 350).

## references/concurrency-memory-model.md

Depth: full claim-by-claim check. The one code block was rewritten, compiled and run.

| Was | Now | Source |
|---|---|---|
| SC-DRF stated as "every access atomic or locked ... behaves as sequentially consistent" | Added the condition that atomics use the default `memory_order_seq_cst`; weaker orders give the guarantee up | https://en.cppreference.com/w/cpp/atomic/memory_order |
| Data race defined as "same object ... no synchronization" | Standard wording: same memory location, at least one write, not both atomic, neither happens before the other | https://eel.is/c++draft/intro.races |
| Acquire and release described only as reordering limits in one thread | Lead with the guarantee: a release store and the acquire load that reads its value create a happens-before edge; the reordering picture kept as the informal view | https://en.cppreference.com/w/cpp/atomic/memory_order |
| "a `seq_cst` store emits `mfence`" (x86) | GCC 16.2 and Clang 23.1 emit `xchg`; `mov`+`mfence` is the other valid encoding; all loads and release stores are plain `mov` | compiled on Compiler Explorer (`g162`, `clang2310`, `-O2`) |
| "ARM ... every order above `relaxed` emits real barriers" | AArch64: `ldar`/`stlr` for acquire, release and `seq_cst`, plain `ldr`/`str` for relaxed; ARMv7: `dmb` | compiled on Compiler Explorer (`arm64g1620`, `armg1620 -march=armv7-a`) |
| SPSC queue block: no includes, `noexcept` on `push`/`pop` although `T`'s copy assignment may throw, `% N` with a comment that `N` "must" be a power of two but nothing enforcing it, capacity not stated | Complete block: includes, `static_assert` that `N` is a power of two, mask instead of `%`, conditional `noexcept`, capacity `N - 1` stated | compiled and run (two threads, 100000 items) on GCC 16.2 and Clang 23.1 with libstdc++ and libc++, also under `-fsanitize=thread`; compiled on MSVC 19.51 |
| ABA version tag as `std::atomic<std::pair<T*, uint64_t>>` | A plain struct `{ T* ptr; std::uint64_t tag; }`; `std::pair` is not trivially copyable in libstdc++ and libc++, so `std::atomic<std::pair<...>>` is ill-formed there; a 16-byte atomic is not lock-free on GCC 16.2 even with `-mcx16` | `static_assert(std::is_trivially_copyable_v<std::pair<int*, std::uint64_t>>)` fails on `g162` and `clang2310 -stdlib=libc++`; https://en.cppreference.com/w/cpp/atomic/atomic ; test program printed `is_lock_free() == 0` |
| "`std::hazard_pointer` proposed for C++26" | In the C++26 draft; no standard library ships it (or `<rcu>`) as of 2026-11 | `kit/.claude/skills/cpp-standards/references/cpp26.md` |
| "O(P) scan per free" | One scan is O(P), usually amortized over a batch of retired objects | wording precision; no numeric claim |
| liburcu variants "qsbr, mb, signal, bp" | qsbr, memb, mb, bp; the signal flavor was removed in liburcu 0.15.0 (2024-12-20) | https://github.com/urcu/userspace-rcu (README.md, ChangeLog: "Complete removal of urcu-signal flavor") |
| Seqlock: "zero writer contention" | One writer at a time (single writer or writers serialized by a lock) | Boehm paper below, section 2 |
| Seqlock: "acquire on the first seq read, release on both seq writes, acquire on the second seq read"; nothing about the data | The data must be `std::atomic` (a concurrent plain read is a data race); reader is acquire load, relaxed data loads, `atomic_thread_fence(memory_order_acquire)`, relaxed seq load; an acquire load of seq alone does not order the earlier relaxed data loads | H.-J. Boehm, "Can Seqlocks Get Along with Programming Language Memory Models?", MSPC 2012 (HPL-2012-68), figures 5 and 6, read from the archived HP Labs copy |
| "`std::mutex`: kernel-assisted sleep; futex on Linux; minimum ~25 ns uncontended" | Uncontended lock and unlock stay in user space (tens of ns, order of magnitude); the futex call is made only under contention | https://man7.org/linux/man-pages/man7/futex.7.html ; the figure is now labelled as order of magnitude |
| "`std::shared_mutex`; write-starvation possible ... use `std::shared_timed_mutex` with timeout" | The standard does not specify reader or writer preference; use a lock with a documented fairness policy where it matters | https://en.cppreference.com/w/cpp/thread/shared_mutex |
| "spurious wakeup is guaranteed by the standard" | The standard permits spurious wakeups | https://en.cppreference.com/w/cpp/thread/condition_variable/wait ("It may also be unblocked spuriously") |
| "Executor model (C++26 P2300 `std::execution`) ... reference implementations today" | In the C++26 draft; no standard library ships it as of 2026-11; `stdexec` is the reference implementation | `kit/.claude/skills/cpp-standards/references/cpp26.md` |

Also added: a pointer to `cpp-modern-idioms` for everyday thread and lock idioms;
`std::move_only_function` (C++23) next to the `std::function` remark.

Checked and found correct: `volatile` gives no atomicity or ordering; `memory_order_relaxed`
description; `memory_order_acq_rel` on read-modify-write; `memory_order_seq_cst` single total order;
Michael-Scott queue and Treiber stack descriptions; the EBR description; `rcu_read_lock` /
`rcu_read_unlock` / `synchronize_rcu` names; `_mm_pause`; TBB names (`tbb::task_arena`,
`tbb::parallel_for`, `tbb::flow::graph`).

Not confirmed against a primary source and left as written (conceptual, low risk): the work-stealing
description; "exponential backoff for high contention".

## references/memory-and-ownership.md

Depth: full claim-by-claim check of the language, library and allocator statements; the timing
figures were not sourced and are now labelled or reworded. The one code block was rewritten,
compiled and run.

| Was | Now | Source |
|---|---|---|
| Arena block: `N` undeclared, no includes (did not compile); bounds check `if (p + n > buf_ + N)` forms an out-of-range pointer before testing it, which is UB and lets the compiler drop the check; two `reinterpret_cast`s | Complete class template on `N` using offsets from the 64-aligned buffer: `if (start > N \|\| n > N - start) throw`; no casts; `[[nodiscard]]`; a sentence explaining why the check compares sizes | https://eel.is/c++draft/expr.add ; compiled and run on GCC 16.2 with `-fsanitize=address,undefined` and Clang 23.1, compiled on MSVC 19.51 (`/W4 /WX`), including an oversize and a `SIZE_MAX` request |
| "`std::pmr::pool_resource`" | `std::pmr::unsynchronized_pool_resource` and `std::pmr::synchronized_pool_resource` (C++17); no `pool_resource` exists | https://en.cppreference.com/w/cpp/header/memory_resource |
| "TCMalloc: thread-local size-class caches (up to 256 KB objects) ... install with `LD_PRELOAD` or link directly" | Per-CPU caches by default, per-thread is the legacy mode; 256 KiB with the default page size; linked in; `LD_PRELOAD` belongs to the older gperftools tcmalloc | https://github.com/google/tcmalloc/blob/master/docs/tuning.md ("The default is for TCMalloc to run in per-cpu mode"); `tcmalloc/common.h` (`kMaxSize = 256 * 1024`); https://github.com/gperftools/gperftools (README) |
| "jemalloc: per-CPU arenas ... background purging thread ... `jemalloc_stats_print`" | Default is four arenas per CPU, `percpu_arena` is opt-in, `background_thread` is off by default; the function is `malloc_stats_print` | https://jemalloc.net/jemalloc.3.html (`opt.narenas`, `opt.percpu_arena`, `opt.background_thread`) |
| "mimalloc: segment-based, thread-owned pages, low metadata overhead" | Per-thread heaps with free lists sharded per page (the documented design point); the overhead claim removed | https://github.com/microsoft/mimalloc (readme, "free list sharding") |
| jemalloc `mallctl("prof.dump")` | Added that it needs a build with `--enable-prof` | https://jemalloc.net/jemalloc.3.html |
| "`std::launder`: required after placement new over an existing object to defeat compiler alias analysis ... (object-lifetime / strict-aliasing)" | The two real cases: a pointer to the storage rather than to the object, and an old object that was not transparently replaced (base-class subobject; `const` or reference member before C++20). Use the pointer placement new returns | https://en.cppreference.com/w/cpp/utility/launder ; https://en.cppreference.com/w/cpp/language/lifetime |
| "`std::bit_cast` ... Prefer it to `reinterpret_cast` + `memcpy` idioms" | `memcpy` is the well-defined pre-C++20 way; the `reinterpret_cast` access is the violation; both types trivially copyable and equal in size | https://en.cppreference.com/w/cpp/numeric/bit_cast |
| "`unique_ptr` - zero overhead" | Same size as a raw pointer and no indirection, but passed by value it goes through memory under the Itanium ABI | https://itanium-cxx-abi.github.io/cxx-abi/abi.html ("non-trivial for the purposes of calls"); `static_assert(sizeof(std::unique_ptr<W>) == sizeof(W*))` and the generated code for a by-value call on GCC 16.2 |
| `shared_ptr` copy "~15-20 cycles uncontended" (two places in the kit: here and code-style) | "tens of cycles uncontended" as an order of magnitude; added that `make_shared` folds the control block into the object's allocation | figure not sourced, so labelled |
| "`malloc` is a global, locking-ish, fragmenting service" | Per-thread caches make the common case cheap; a miss takes a lock; mixed sizes fragment. Cost is not bounded per call | wording; no numeric claim |
| "`malloc` fast path ~20-50 ns ... arena bump ~1-2 ns" | Labelled order of magnitude: tens of nanoseconds; a few instructions | not sourced, so labelled |
| "Pointer chases are 60-100 ns each; contiguity is the single biggest constant-factor lever in C++" | A chase that misses every cache level costs a DRAM access (order of 100 ns) and cannot be prefetched; the superlative removed | not sourced, so reworded |
| "32-bit indices over 64-bit pointers halves footprint and doubles cache density" | True of the link fields only; reworded | arithmetic |
| NUMA remote access "~1.5-2× (roughly +40-150 ns depending on hop count)" | "often quoted as 1.5-2×; depends on the machine - measure it" | not sourced, so labelled |
| "disable THP" | "set THP to `madvise` or `never`" with the sysfs path, marked as an administrator's setting | https://docs.kernel.org/admin-guide/mm/transhuge.html |
| "a GB/s of memory bandwidth" | "1 GB/s" (1M msg/s x 1 KB) | arithmetic |

Checked and found correct: a user-declared destructor suppresses the implicit move operations
(https://en.cppreference.com/w/cpp/language/move_constructor); `sizeof(std::shared_ptr<T>)` is two
pointers (compiled); 56 of 64 bytes is 87.5%; `std::pmr::monotonic_buffer_resource` and
`std::pmr::vector`; `std::hardware_destructive_interference_size` (C++17); first-touch placement and
`numactl --interleave`; `MAP_HUGETLB`, `hugetlbfs`; `mlockall`; Massif `--pages-as-heap=yes`
(https://valgrind.org/docs/manual/ms-manual.html); placement new needs an explicit destructor call.

Not confirmed and left as the author's design guidance: the allocation-strategy table, the
fragmentation advice, the "known production incident class" remark on `shared_ptr` destruction.

## references/language-mastery.md

Depth: full claim-by-claim check (the file is a checklist; every item with a checkable fact was
checked).

| Was | Now | Source |
|---|---|---|
| "`i = i++` is UB" | UB until C++17, well-defined since (right operand of an assignment is sequenced first); `i = ++i + i++` and `n = ++i + i` are UB in every standard; `f(++i, ++i)` is unspecified since C++17 | https://en.cppreference.com/w/cpp/language/eval_order (the assignment rule, "E2 is sequenced before E1", and the examples) |
| "Null pointer dereference (including pointer arithmetic on null)" | Adding a non-zero offset to a null pointer is UB; adding zero is defined | https://en.cppreference.com/w/cpp/language/operator_arithmetic |
| "Uninitialized reads: local variables, padding bytes in structs sent over the network" listed as UB | UB up to C++23 for a local's indeterminate value; erroneous behaviour in the C++26 draft; copying padding as bytes is not UB but leaks memory contents | `kit/.claude/skills/cpp-standards/references/cpp26.md` ; https://en.cppreference.com/w/cpp/language/default_initialization |
| "mandatory elision in C++17 for prvalue return — do not `std::move` a return value from a function, it defeats NRVO" | Separated: prvalue return is guaranteed since C++17; NRVO is optional with a move fallback; `return std::move(local);` prevents it | https://en.cppreference.com/w/cpp/language/copy_elision |
| "universal references `T&&`" | "forwarding references" with the common name noted | https://en.cppreference.com/w/cpp/language/reference |
| "SFINAE ... replaced by concepts in C++20" | "in C++20 code concepts replace most uses"; `std::void_t` tagged C++17 | https://en.cppreference.com/w/cpp/types/void_t |
| Features listed without a standard | Tags added: `if constexpr`, structured bindings, `variant`, `optional`, fold expressions (C++17); concepts, coroutines, `span` (C++20); a note that C++23 library support differs per library | `kit/.claude/skills/cpp-standards/references/` |
| "`std::span` (non-owning view — zero overhead)"; "Policy-based design ... with zero runtime cost" | "a non-owning pointer-and-size view"; "resolved at compile time (no dynamic dispatch)" | performance claim without a source replaced by what is guaranteed |
| "Every item allows the compiler to silently produce incorrect code" | The program has no defined behaviour and the compiler may assume it never happens | https://en.cppreference.com/w/cpp/language/ub |
| "Signed integer overflow (use `__builtin_add_overflow` or `unsigned`)" | Builtin marked as GCC/Clang; C++26 draft saturating functions named with the post-rename names | `kit/.claude/skills/cpp-standards/references/cpp26.md` |
| "TSan detects most but not all races" | TSan reports only races on executed paths in instrumented code | https://clang.llvm.org/docs/ThreadSanitizer.html |
| "Versioned symbols with `__asm__(\".symver\")`" | The `.symver` directive, or `__attribute__((symver(...)))` since GCC 10 | https://gcc.gnu.org/gcc-10/changes.html ; https://gcc.gnu.org/onlinedocs/gcc/Common-Function-Attributes.html |

Checked and found correct: `std::move` is a cast; `std::expected`, `std::flat_map`, `std::mdspan`,
`std::print` are C++23; `std::bit_cast` is C++20; strict-aliasing and out-of-bounds items; the ABI
break list; `extern "C"` removes mangling; PIMPL for ABI stability.

## references/debugging-sanitizers.md

Depth: full claim-by-claim check against the Clang 23.1 and GCC 16 documentation, the man pages and
the tools' own manuals. This file had the most factual errors of the set.

| Was | Now | Source |
|---|---|---|
| UBSan row: "signed overflow, null deref, bad cast, OOB, strict aliasing" | Signed overflow, invalid shifts, null dereference, misaligned access, out-of-bounds indexing of arrays whose bound is known, unreachable code reached, missing `return`. Strict aliasing removed: UBSan has no such check; Clang's separate experimental TypeSanitizer (`-fsanitize=type`) does that | https://releases.llvm.org/23.1.0/tools/clang/docs/UndefinedBehaviorSanitizer.html (list of checks); https://clang.llvm.org/docs/TypeSanitizer.html |
| "bad cast" listed as part of `-fsanitize=undefined` | New note: the check is `-fsanitize=vptr`; GCC 16 lists it under `-fsanitize=undefined`; Clang 23 excludes it from the `undefined` group ("All of the checks listed above other than float-divide-by-zero, unsigned-integer-overflow, implicit-conversion, local-bounds, vptr and the nullability-* group"), needs RTTI, no trap mode | Clang 23.1 UBSan page above; https://gcc.gnu.org/onlinedocs/gcc/Instrumentation-Options.html (`-fsanitize=vptr` listed as a suboption of `-fsanitize=undefined`) |
| "OOB" | "out-of-bounds indexing of arrays whose bound is known" (`-fsanitize=bounds` covers only that; heap overruns are ASan's job) | Clang UBSan page ("in cases where the array bound can be statically determined"); GCC `-fsanitize=bounds` |
| Nothing about recovery | Added: without `-fno-sanitize-recover`, most UBSan findings print and the program exits 0 | `kit/.claude/braniac/BRANIAC.md` "Commands"; Clang UBSan page |
| TSan row: "data races on non-atomic shared memory" | "data races; an experimental detector also reports lock-order inversions on pthread locks" | https://github.com/google/sanitizers/wiki/ThreadSanitizerDeadlockDetector |
| "TSan instruments `std::atomic` operations but cannot see races through `volatile`, SIMD intrinsics, or inline assembly" | TSan reports only races on executed paths and sees only code compiled with `-fsanitize=thread`; uninstrumented libraries and inline assembly are invisible and can cause false reports. The `volatile` and SIMD claims were removed: `volatile` accesses are ordinary instrumented accesses (GCC even has `--param tsan-distinguish-volatile`), and no source says intrinsics are skipped | https://clang.llvm.org/docs/ThreadSanitizer.html ; https://github.com/google/sanitizers/wiki/ThreadSanitizerCppManual ("Non-instrumented code"); GCC Instrumentation Options |
| "ASan + TSan are mutually exclusive" | ASan, TSan and MSan are mutually exclusive; UBSan can be added to the ASan build | GCC Instrumentation Options (`-fsanitize=thread` "cannot be combined with -fsanitize=address, -fsanitize=leak"); `BRANIAC.md` |
| "UBSan trap mode: `-fsanitize-undefined-trap-on-error` ... use in CI" | `-fsanitize-trap=undefined`; the old spelling is deprecated in GCC; trap mode gives no report, so CI should prefer `-fno-sanitize-recover=all` | GCC Instrumentation Options ("-fsanitize-undefined-trap-on-error option is deprecated equivalent of -fsanitize-trap=all"); Clang UBSan page |
| "Sanitizers add 2×–10× runtime overhead" | Per tool, from the documentation: ASan about 2×, MSan about 3×, TSan about 5×–15× and 5×–10× memory | https://clang.llvm.org/docs/AddressSanitizer.html ; https://clang.llvm.org/docs/MemorySanitizer.html ; https://clang.llvm.org/docs/ThreadSanitizer.html |
| LSan "included in ASan by default" | On by default on Linux; on macOS set `ASAN_OPTIONS=detect_leaks=1` | Clang AddressSanitizer page |
| rr: "Not compatible with DPDK or applications that require real-time scheduling" | The documented limits and what follows from them: single-core emulation; cannot record processes that share memory with anything outside the recording | https://rr-project.org/ |
| "hardware watchpoints (4 on x86) have no runtime overhead" | "do not slow the program, unlike software watchpoints, which single-step it" | https://sourceware.org/gdb/current/onlinedocs/gdb.html/Set-Watchpoints.html |
| Memcheck "10–30× slowdown" | "about 20–30×" as the manual says | https://valgrind.org/docs/manual/quick-start.html ("much slower (eg. 20 to 30 times)") |
| "Helgrind ... detects races missed by TSan due to a different instrumentation strategy; slower than TSan" | Works on the unmodified binary, so it covers code that cannot be rebuilt with TSan; the comparison claims removed | https://valgrind.org/docs/manual/hg-manual.html |
| "record mean + p99 per test" and fixed thresholds "mean >5% or p99 >15%" | Google Benchmark reports mean, median and standard deviation over repetitions, not percentiles; the threshold comes from measured noise; `tools/compare.py` and a pointer to `benchmarking-and-statistics.md` | https://github.com/google/benchmark/blob/main/docs/user_guide.md ; https://github.com/google/benchmark/blob/main/docs/tools.md |
| "disable hyperthreading on the benchmark core during CI:" followed by a loop that sets the frequency governor | The loop is labelled as what it is (the governor), and the whole item as machine settings an administrator applies with root | kit safety rules |
| "`perf stat --null` to verify counter availability ... use `perf_event_paranoid = -1` or equivalent" | `perf stat -e cycles,instructions true` and look for `<not supported>` / `<not counted>`; `--null` starts no counters; access is governed by `perf_event_paranoid` and `CAP_PERFMON`, set by the administrator (the advice to set -1 removed: it weakens a security control) | https://man7.org/linux/man-pages/man1/perf-stat.1.html ("null run - Don't start any counters"); `tools/perf/util/stat-display.c`; https://docs.kernel.org/admin-guide/perf-security.html |

Added at the top: pointers to `BRANIAC.md` "Commands" and to `cpp-testing`; MSVC has
`/fsanitize=address` only.

Checked and found correct: ASan flags and what it detects; MSan needs every library instrumented;
`rr record` / `rr replay` and reverse execution commands; `break ... if`, `watch -l`,
`thread apply all bt`; Massif `--pages-as-heap=yes` and `ms_print`; Callgrind and KCachegrind;
`--benchmark_format=json`.

Not confirmed and left as the author's advice: "`-g -O1` for debuggable builds"; "`-O0` is too slow
for race reproduction".

## references/performance-engineering.md

Depth: full claim-by-claim check. The one code block was rewritten and compiled against Google
Benchmark.

| Was | Now | Source |
|---|---|---|
| Benchmark block: called an undeclared `compute()` (did not compile); `ClobberMemory()` after `DoNotOptimize` of an `int`; `SetBytesProcessed(state.iterations() * sizeof(int))` mixing signed and unsigned | Complete translation unit (`BM_Sum` over a vector, input hidden with `DoNotOptimize`, byte count computed in `int64_t`, `BENCHMARK_MAIN()`) | compiled with GCC 16.2 and Clang 23.1, `-std=c++17 -Wall -Wextra -Wpedantic -Werror`, Compiler Explorer library `benchmark` (trunk and 1.6.2); compile only, not linked or run |
| "`DoNotOptimize(x)`: forces `x` into a register; prevents dead-store elimination" | Forces the result to be stored in memory or a register; does not stop constant folding of a known result | https://github.com/google/benchmark/blob/main/docs/user_guide.md ("Preventing Optimization") |
| "`ClobberMemory()`: emits a compiler barrier preventing reordering across it" | Forces the compiler to perform all pending writes to global memory | same |
| "`sudo cpupower frequency-set -g performance`" | The command without `sudo`, stated as a root-only machine setting the user or an administrator applies | kit safety rules (`BRANIAC.md`) |
| "Core isolation: `taskset -c 3 ./bench` to pin to an isolated core" | `taskset` pins; isolation is a separate machine setting | https://man7.org/linux/man-pages/man1/taskset.1.html |
| "`RDTSC` / `RDTSCP`: raw TSC read (~5 cycles); `RDTSCP` serializes the read" | Tens of cycles (labelled, measure); neither instruction is serializing; `RDTSCP` waits for earlier instructions, `LFENCE` after it (or before `RDTSC`) orders the rest | Intel SDM text for RDTSC and RDTSCP as mirrored at https://www.felixcloutier.com/x86/rdtscp and https://www.felixcloutier.com/x86/rdtsc ("is not a serializing instruction") |
| "calibrate TSC frequency: `cat /sys/devices/system/cpu/cpu0/tsc_freq_khz`" | Removed: mainline Linux has no such file. Replaced by CPUID leaf 15H and the kernel's boot calibration message | `Documentation/ABI/testing/sysfs-devices-system-cpu` in the kernel tree (no `tsc_freq` entry); `arch/x86/kernel/tsc.c` ("Detected ... MHz TSC", "Refined TSC clocksource calibration"); Intel SDM CPUID leaf 15H |
| "`clock_gettime(CLOCK_MONOTONIC)`: ~20–40 ns overhead ... `CLOCK_MONOTONIC_RAW` to bypass NTP-adjustment jitter" | Tens of nanoseconds through the vDSO (labelled); RAW "is not subject to NTP frequency adjustment" | https://man7.org/linux/man-pages/man2/clock_gettime.2.html |
| "LTO: `-flto` (thin LTO with `-flto=thin` for faster link)" | `-flto=thin` is Clang's ThinLTO; GCC has `-flto=auto` and `-flto=<jobs>` | https://clang.llvm.org/docs/ThinLTO.html ; https://gcc.gnu.org/onlinedocs/gcc/Optimize-Options.html |
| PGO flags given without a compiler | GCC spelling, plus Clang's `-fprofile-instr-generate` / `-fprofile-instr-use` and `llvm-profdata` | https://clang.llvm.org/docs/UsersManual.html (profile-guided optimization) |
| "BOLT ... significant wins on instruction-cache pressure in large binaries" | What it does, and "measure the gain" | https://github.com/llvm/llvm-project/blob/main/bolt/README.md |
| "AFDO (AutoFDO)" with no flags | `-fauto-profile` (GCC), `-fprofile-sample-use` (Clang) | GCC Optimize Options; Clang Users Manual |
| "VTune Memory Access perspective", "VTune Threading perspective", "ASan allocation stats" | "VTune Profiler's Memory Access analysis", "Threading analysis"; the ASan item removed (ASan is not an allocation profiler) | https://www.intel.com/content/www/us/en/docs/vtune-profiler/user-guide/current/memory-access-analysis.html |
| `perf record -g` with no note on unwinding; stalled-cycles events listed as always present | Added: `-g` uses frame pointers by default (`--call-graph dwarf` or `lbr` otherwise); the stalled-cycles events are not on every CPU | https://man7.org/linux/man-pages/man1/perf-record.1.html ("Default is \"fp\"") |
| Coordinated omission explained as "measures service time only when the system is not backlogged" | Reworded to the mechanism: a closed-loop generator stops sending during a stall; measure from the scheduled send time | reworded for accuracy; concept from the HdrHistogram documentation |
| "HdrHistogram_c or the Java reference for interop" | "`HdrHistogram_c`, the C port of the Java original" | https://github.com/HdrHistogram/HdrHistogram_c (`hdr_record_value`, `hdr_value_at_percentile` in `hdr_histogram.h`) |

Checked and found correct: `--benchmark_repetitions`, `--benchmark_report_aggregates_only`;
`perf mem record`, `perf lock record`; `constant_tsc`; `-fprofile-generate` / `-fprofile-use`.

## references/code-style-and-doctrine.md

Depth: full claim-by-claim check of the language, flag and tool statements; the canonical example
was corrected, compiled and run. Cycle counts are labelled, not sourced.

| Was | Now | Source |
|---|---|---|
| "West const style: write `int const&`, not `const int&`" | "East const style": `int const&` is east const (the name was the wrong way round). Added that `const int&` is the notation the Core Guidelines recommend (NL.26) and that a repo's convention wins | https://isocpp.github.io/CppCoreGuidelines/CppCoreGuidelines#rl-const |
| Canonical example used `std::ref` without `<functional>` | `#include <functional>` added; includes sorted; the final `load()` calls given an explicit `memory_order` (the file's own rule) | original failed on Clang 23.1 with libc++ ("no member named 'ref' in namespace 'std'"); corrected block compiled and run on GCC 16.2, Clang 23.1 (libstdc++ and libc++), compiled on MSVC 19.51 |
| Example claimed to meet the bar on every compiler | Note added: MSVC `/W4` reports C4324 for any over-aligned type, so `/W4 /WX` fails without `/wd4324` | compiled on `vcpp_v19_51_VS18_6_x64` |
| "inflating runtime several-fold. Padding trades 56 bytes" | "How much slower depends on the machine: measure both variants. On x86-64 the padding costs 56 bytes" | `std::hardware_destructive_interference_size` printed 64 on x86-64 (GCC 16.2, Clang 23.1) and is 256 on AArch64 GCC 16.2 |
| `alignas(std::hardware_destructive_interference_size)` with no caveat | C++17, `<new>`; value is per target and compiler, so keep it out of public ABI layouts | https://en.cppreference.com/w/cpp/thread/hardware_destructive_interference_size ; https://gcc.gnu.org/gcc-12/changes.html (`-Winterference-size`) |
| "`noexcept` ... (no exception tables on that path, enables more aggressive inlining and move selection)" | Callers need no unwind path around the call; containers move on reallocation only if the move constructor is `noexcept` | https://en.cppreference.com/w/cpp/utility/move_if_noexcept |
| "`-O3` — aggressive optimization plus vectorization" | Both compilers vectorize at `-O2` already (GCC since 12, very-cheap cost model; Clang's vectorizers on by default) | https://gcc.gnu.org/gcc-12/changes.html ; https://llvm.org/docs/Vectorizers.html |
| "`-flto=thin` for faster link" under a `g++` line | Clang: `-flto=thin`; GCC: `-flto=auto` | https://clang.llvm.org/docs/ThinLTO.html ; https://gcc.gnu.org/onlinedocs/gcc/Optimize-Options.html |
| "`-ffast-math` is required to unlock vectorization of floating-point reductions" | Reassociation is what is needed: `-ffast-math`, or `-fassociative-math -fno-signed-zeros -fno-trapping-math`, or `#pragma omp simd reduction` with `-fopenmp-simd`; results can change | GCC Optimize Options (`-fassociative-math` "requires that both -fno-signed-zeros and -fno-trapping-math be in effect") |
| "cost of `seq_cst` (memory fences, `mfence` on x86 stores) vs acquire/release (free on x86 loads, real barriers on ARM)" | `xchg` or `mov`+`mfence` on x86 stores; `ldar`/`stlr` on AArch64 | Compiler Explorer output, see concurrency-memory-model above |
| "Cache line = 64 bytes (x86-64), 128 bytes on Apple M-series" | 64 on x86-64; read it from the machine elsewhere (`getconf LEVEL1_DCACHE_LINESIZE`, `sysctl hw.cachelinesize`) | the 128-byte figure was not confirmed from a primary source |
| `shared_ptr` refcount "~15–20 cycles each"; "Branch misprediction ≈ 15–20 cycles" | "tens of cycles"; "on the order of 15–20 cycles on current x86 cores", under a header note that cycle counts are illustrations | not sourced, so labelled |
| "`[[likely]]` / `[[unlikely]]` ... helps instruction-cache locality, not just prediction" | Tagged C++20; "only with a measurement: a wrong hint makes the code slower" (matches the kit's performance rule) | `kit/.claude/rules/performance.md` |
| "PGO is a near-free win" | "needs no source change" | marketing wording |
| ALL_CAPS for compile-time constants, with no caveat | Kept as the author's style, with a note that the Core Guidelines (NL.9) and the kit's coding-style rule keep ALL_CAPS for macros only | https://isocpp.github.io/CppCoreGuidelines/CppCoreGuidelines#rl-all-caps |
| "Release = -O3 -DNDEBUG" | "with GCC and Clang" | `Modules/Compiler/GNU.cmake` in the CMake source (`_FLAGS_RELEASE_INIT " -O3"`, `" -DNDEBUG"`) |
| Toolchain table: "GCC 13, Clang 17, MSVC 19.4x"; "VTune Amplifier" | GCC 16.2, Clang 23.1, MSVC 19.51 (2026-11); "Intel VTune Profiler"; section 8 added to the table of contents | brief; Intel VTune Profiler documentation |

Added at the top: this is the style for standalone teaching code; a repo's formatter, naming,
comments and standard win; pointers to `cpp-coding-standards`, `cpp-build-tooling`, `cpp-testing`.

Checked and found correct: `std::endl` flushes; a user-declared destructor suppresses implicit move
generation; `sizeof` of the two padding examples is 24 and 16 on x86-64 (GCC 16.2 and MSVC 19.51,
`static_assert`); `[[gnu::cold]]`; `-fprofile-generate` / `-fprofile-use`; `-fsanitize` flags and
what each catches; the clang-tidy check groups named exist; `ctest --test-dir`.

## references/hardware-substrate.md

Depth: full check of every interface, flag, event and instruction-set statement. The hardware
figures (cache sizes, cycle counts, latencies) could not be tied to a fetched vendor document, so
they are labelled as order-of-magnitude illustrations in a header note and the two microarchitecture
figures were removed.

| Was | Now | Source |
|---|---|---|
| "`perf stat -e l1d.pending_miss.pending`" | Intel's event is `l1d_pend_miss.pending`; `perf list` shows what the CPU has | https://github.com/intel/perfmon (`SKL/events/skylake_core.json`: `L1D_PEND_MISS.PENDING`) |
| "SSE4.2 baseline (128-bit)" | SSE2 is the x86-64 baseline; SSE4.2 is in `x86-64-v2`, AVX2 in `v3`, AVX-512 in `v4` | x86-64 psABI, micro-architecture levels table (https://gitlab.com/x86-psABIs/x86-64-ABI); https://gcc.gnu.org/onlinedocs/gcc/x86-Options.html |
| "misaligned loads cost 1–3 extra cycles on x86, segfault on strict-alignment targets (ARM SVE)" | The aligned-load forms fault (#GP) on a misaligned address; the unaligned forms accept any address; line- or page-straddling accesses are the case to measure. The ARM SVE claim was removed (no source supports it) | Intel SDM text for MOVAPS as mirrored at https://www.felixcloutier.com/x86/movaps ("must be aligned ... or a general-protection exception (#GP) will be generated") |
| "`aligned_alloc(64, n)`" with no conditions | C++17; `n` must be a multiple of the alignment; not in the Microsoft C runtime (`_aligned_malloc` there) | https://en.cppreference.com/w/cpp/memory/c/aligned_alloc |
| "ROB size (Intel Skylake 224 µops, Zen 4 320)" | "a few hundred µops on current cores (the exact size is in the vendor's optimization manual)" | figures not confirmed from a fetched vendor document, so removed |
| "Cache line: ... 128 bytes on Apple M-series" | 64 on x86-64; read it from the machine elsewhere | not confirmed from a primary source |
| Cache sizes "L2 (256 KB–1 MB)", "L3/LLC (8–64 MB)" | Ranges widened (L2 up to 2 MB, L3 several MB to hundreds of MB) and covered by the header note | labelled as illustration |
| "remote adds 40–150 ns depending on hop count — measure with `numactl --hardware` and the `stream` benchmark" | The number removed; `numactl --hardware` shows topology and distances (it does not measure), STREAM measures | https://man7.org/linux/man-pages/man8/numactl.8.html |
| "TLB miss cost: 100–300 cycles for a page-walk on a cold TLB" | Tens of cycles with cached page-table entries, hundreds without | labelled as illustration |
| "Disable THP ... (`echo never > ...`) because THP collapse causes latency spikes" | Set THP to `madvise` or `never`, written as root | https://docs.kernel.org/admin-guide/mm/transhuge.html |
| "Store-to-load forwarding ... in ~4 cycles; forwarding fails when size or alignment mismatches" | "in a few cycles"; fails when the load is wider than the store or only partly overlaps it | labelled; mechanism as described in the Intel optimization manual (not re-fetched) |
| "throughput = how many per cycle" | "how many can start per cycle (tables usually give its reciprocal)"; which one bounds a dependency chain | wording |
| "pointer-chasing ... is not [prefetched]"; "array-of-structures kills vectorization"; "lane-shuffle patterns that defeat the vectorizer" | "mostly is not, because the next address is known only when the load completes"; AoS "forces gathers or shuffles"; the vague phrase replaced by the missed-optimization report flags | `-fopt-info-vec-missed` (GCC Developer Options), `-Rpass-missed` (Clang Users Manual) |

Checked and found correct: `__builtin_prefetch(addr, rw, locality)`
(https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html); `perf c2c`
(https://man7.org/linux/man-pages/man1/perf-c2c.1.html); `numa_alloc_onnode`, `mbind`,
`set_mempolicy`, `pthread_setaffinity_np`, `sched_setaffinity`; `MAP_HUGETLB`, `MADV_HUGEPAGE`
(man pages); `mlockall(MCL_CURRENT | MCL_FUTURE)`; `_mm256_*` / `_mm512_*` families and `__mmask16`;
`perf stat -e instructions,cycles`.

Not confirmed (left, covered by the header note): the individual cache latencies and DRAM latency;
the named microarchitectures (Alder Lake, Zen 4, Neoverse N2) are only examples.

## references/latency-and-queueing.md

Depth: full check of the formulas, the clock and kernel statements and the cited results. The
"numbers to carry" are labelled as order-of-magnitude, not sourced.

| Was | Now | Source |
|---|---|---|
| "Page faults: Minor: page not present in TLB; Major: page swapped out" | Minor: page in memory but not yet mapped in the page table, no I/O; major: must be read from disk or swap. A TLB miss is not a page fault | https://man7.org/linux/man-pages/man2/getrusage.2.html (`ru_minflt`: "page faults serviced without any I/O activity") |
| "Van Emde Boas tree layout: ... O(log N / log log N) cache misses vs O(log N) for pointer-based trees" | O(log_B N) cache misses for any line size B, vs about log2(N/B) for binary search | E. Demaine, "Cache-Oblivious Algorithms and Data Structures" (2002), theorems 3 and 8 (https://erikdemaine.org/papers/BRICS2002/paper.pdf) |
| "Blocked matrix multiply: ... B ≈ sqrt(M/3) ... removes the O(N³/B) miss traffic of the naive triple loop" under the heading "Cache-oblivious" | Labelled cache-aware; tile side and line size given separate letters; standard loop O(N² + N³/B), blocked or recursive O(N²/B + N³/(B·sqrt(M))); heading changed to "Cache-aware, cache-oblivious and scheduling algorithms" | same survey, theorem 4 and section 3.2.3 |
| "only hedge after the p90 latency threshold elapses, so the extra load is a few percent" | After the 95th-percentile expected latency, about 5% extra load | J. Dean and L. A. Barroso, "The Tail at Scale", CACM 56(2), 2013 ("more than the 95th-percentile expected latency ... limits the additional load to approximately 5%") |
| "M/M/1: W ≈ S/(1−ρ); at ρ=0.9 the wait is ~10× service time" | That formula is the mean response time; at ρ=0.9 it is 10× the service time, of which 9× is waiting | M/M/1 results: T = 1/(µ−λ), Wq = ρ/(µ−λ) |
| "mean queue length E[N] = ρ/(1 − ρ); mean wait E[W] = ρ/(µ(1 − ρ))" | Named precisely: mean number in the system; mean wait in the queue; response time added | same |
| "M/D/1: deterministic service time halves queue length vs M/M/1" | Halves the mean wait in the queue and the mean number waiting; Pollaczek-Khinchine formula given | Pollaczek-Khinchine: E[Wq] = ρ(1 + C²)/(2µ(1 − ρ)); C = 1 for M/M/1, 0 for M/D/1 |
| "EDF: optimal for meeting individual deadlines on one processor; infeasible above total utilization 1.0" | Conditions stated: preemptive, one processor, independent periodic tasks with deadline = period | C. L. Liu and J. W. Layland (1973), cited in https://docs.kernel.org/scheduler/sched-deadline.html |
| "`RDTSC`: verify `constant_tsc`, `nonstop_tsc`, `tsc_reliable` ...; serialize with `rdtscp`/`lfence`" | `constant_tsc` and `nonstop_tsc`; neither instruction is serializing, add `lfence` | Intel SDM text at https://www.felixcloutier.com/x86/rdtscp ; `tsc_reliable` dropped (not confirmed as a general requirement) |
| "`CLOCK_MONOTONIC_RAW`: not NTP-adjusted; correct for measuring elapsed time"; "`CLOCK_REALTIME` ... can step backward on NTP correction" | Man-page wording: raw hardware-based time not subject to frequency adjustment (Linux-specific); `CLOCK_REALTIME` jumps when the time is set; `std::chrono::steady_clock` named as the C++ monotonic clock | https://man7.org/linux/man-pages/man2/clock_gettime.2.html |
| `clock_gettime` row: "vDSO miss or fallback to syscall / Verify vDSO mapping" | The call becomes a real system call; confirm with `strace -c` | https://man7.org/linux/man-pages/man7/vdso.7.html |
| "Log-normal is common in I/O-bound systems; heavy tails appear in CPU-bound systems with lock contention"; "The central limit theorem does not apply to p99+ tails" | Distributions are right-skewed and often multi-modal: record the histogram; the CLT describes means, not tails | the two distribution claims had no source and were removed |
| "PGO/LTO ... routinely buy 5-20% with zero code change" | "need no code change and are worth measuring early" | no source for the figure |
| Quick table: "LLC ~15 ns, DRAM ~80 ns", "TLB miss ~100+ ns walk", "Context switch ~1-5 µs", "malloc ~20-50 ns", "Syscall ~100-300 ns", "Cross-NUMA ~1.5-2× local" | Given as ranges or orders of magnitude, with a line above the table saying so; the TLB row made consistent with hardware-substrate.md | not sourced, so labelled |
| Fan-out: "P(all fast) = p^100" | Added "for independent shards; 0.99^100 ≈ 0.37" | arithmetic |
| `isolcpus` as the only isolation mechanism | "CPU isolation (`isolcpus` at boot or cpusets)" | https://docs.kernel.org/admin-guide/kernel-parameters.html (`isolcpus=`: "Use cpusets for a dynamic configuration") |

Checked and found correct: Little's Law and the 10k rps x 50 ms = 500 example; `RTLD_NOW`,
`LD_BIND_NOW`; `CLOCK_MONOTONIC` never goes backwards and is affected by frequency adjustment (man
page); tied requests (Dean and Barroso); token bucket; WFQ description; `mlockall`.

Not confirmed and left as the author's guidance: the example budget tables; "keep hot resources
below ~70-80% utilization"; "~tens of GB/s per socket" memory bandwidth (covered by the header
note).

## references/event-driven-realtime.md

Depth: full check of every kernel interface and of the Disruptor statements against the man pages,
the kernel documentation and the Disruptor's own paper and source.

| Was | Now | Source |
|---|---|---|
| "verify with `cat /proc/self/status \| grep VmPin`" | `grep VmLck /proc/<pid>/status`: locked memory is `VmLck`; `VmPin` is a different counter, and `cat /proc/self/...` reports on `cat` itself | https://man7.org/linux/man-pages/man5/proc_pid_status.5.html |
| "registered buffers ... are DMA-pinned and zero-copy; ... a fixed buffer with `IORING_OP_READ_FIXED` is the highest-throughput path" | Buffers are mapped into the kernel and locked in memory once, charged to `RLIMIT_MEMLOCK`; used with the fixed opcodes. The "zero-copy" and "highest-throughput" claims removed | https://man7.org/linux/man-pages/man2/io_uring_register.2.html |
| "`IORING_SETUP_SQPOLL` ... (zero-syscall submission)" | No system call while the kernel thread is awake; after `sq_thread_idle` it sets `IORING_SQ_NEED_WAKEUP` and `io_uring_enter` is needed | https://man7.org/linux/man-pages/man2/io_uring_setup.2.html |
| "registered files skip the fd-table lookup per op" | The kernel keeps a long-term reference instead of taking one per operation | io_uring_register(2) |
| Disruptor: "the producer claims a slot via CAS on the sequence counter" | Single producer: a plain counter; multiple producers: CAS | https://lmax-exchange.github.io/disruptor/disruptor.html |
| Disruptor: "false sharing eliminated by padding each entry to cache-line size" | The sequence counters are padded (`Sequence` has padding on both sides of its value); entries are not | `Sequence.java` in https://github.com/LMAX-Exchange/disruptor |
| Wait strategies: "`YieldingWaitStrategy` (yields after N spins)", "`BlockingWaitStrategy` (lowest CPU, highest latency)" | Spins 100 times then yields; blocking is the default and uses a lock and condition variable | `YieldingWaitStrategy.java` (`SPIN_TRIES = 100`); Disruptor user guide |
| "`SCHED_FIFO`: ... runs until it blocks or yields" | Or is preempted by a higher priority; plus the default real-time throttling (950000 of 1000000 µs) | https://man7.org/linux/man-pages/man7/sched.7.html |
| "`SCHED_DEADLINE`: ... the kernel guarantees `runtime` CPU time within every `period`" | Stated with its conditions: runtime ≤ deadline ≤ period, admission test, throttling on overrun | sched(7); https://docs.kernel.org/scheduler/sched-deadline.html |
| "`isolcpus=3,4` ... removes CPUs from the scheduler; `nohz_full` stops the tick" | Removes them from general scheduler balancing, fixed until reboot (cpusets at run time); tick stopped whenever possible, needs `CONFIG_NO_HZ_FULL` | https://docs.kernel.org/admin-guide/kernel-parameters.html (`isolcpus=`, `nohz_full=`) |
| "`_mm_pause()` ... reduces pipeline pressure and power ...; without it, spin loops cause memory-order machine clears" | Reduces power and avoids the memory-order-violation penalty on loop exit | Intel SDM text for PAUSE as mirrored at https://www.felixcloutier.com/x86/pause |
| "`CONFIG_PREEMPT_RT`: converts most spinlocks to sleeping locks; converts interrupt handlers to kernel threads; enables real-time priorities throughout. Use when you need deterministic sub-100 µs latency" | Kernel documentation wording (rtmutex-based locks, forced threaded interrupts); in mainline since Linux 6.12; the 100 µs figure removed, `cyclictest` named as the way to measure | https://docs.kernel.org/core-api/real-time/theory.html ; https://kernelnewbies.org/Linux_6.12 |
| "multi-millisecond latency spikes" on a standard kernel | Mechanism without the figure | no source for the figure |
| "~20–50 ns reaction time" | "tens of nanoseconds, order of magnitude" | labelled |

Checked and found correct: `EPOLLET`, `EPOLLONESHOT`, `EPOLLEXCLUSIVE` (Linux 4.5, thundering herd)
(https://man7.org/linux/man-pages/man2/epoll_ctl.2.html); reactor and proactor descriptions;
`SCHED_RR`; `rcu_nocbs`; the single-writer principle; pre-allocated ring entries;
`mlockall(MCL_CURRENT | MCL_FUTURE)`.

Read but not re-fetched (left as written): `/proc/irq/N/smp_affinity_list`;
`PTHREAD_PRIO_INHERIT`.

## references/networking-kernel-bypass.md

Depth: full check of the socket options, kernel and DPDK statements. Latency figures removed or
labelled; the RDMA and RoCE operational statements were softened because no primary source was
fetched for them.

| Was | Now | Source |
|---|---|---|
| "GRO: the NIC coalesces packets before delivery — reduces interrupts but adds ~50–200 µs latency" | GRO is done by the kernel in software and reduces packets processed, not interrupts; it holds packets only when `gro_flush_timeout` is set; interrupt coalescing (`ethtool -C ... rx-usecs`) is the interrupt-for-delay trade. The latency figure removed | https://docs.kernel.org/networking/segmentation-offloads.html ; https://docs.kernel.org/networking/napi.html ; https://man7.org/linux/man-pages/man8/ethtool.8.html |
| "disable with `TCP_QUICKACK` (must be set on every send)" | The flag is not permanent; the stack can leave quickack mode, so it is re-set (typically after each receive) | https://man7.org/linux/man-pages/man7/tcp.7.html ("This flag is not permanent") |
| "Linux delays ACK by 40 ms by default; interacts with Nagle to cause 200 ms latency" | Between 40 ms and 200 ms (`TCP_DELACK_MIN` = HZ/25, `TCP_DELACK_MAX` = HZ/5) | `include/net/tcp.h` in the kernel source |
| "Nagle coalesces small writes up to 200 ms if an ACK is pending" | Nagle holds a small segment while earlier data is unacknowledged; the delay is the peer's ACK delay | tcp(7), `TCP_NODELAY` |
| "Zero-copy Tx: `rte_pktmbuf` descriptors" | `rte_mbuf` buffers from an `rte_pktmbuf_pool` | https://doc.dpdk.org/guides/prog_guide/mbuf_lib.html |
| "`rte_ring`: lock-free SPSC/MPMC ring" | "lockless FIFO" with the modes the guide names, and its documented weakness under overcommit (RTS/HTS modes) | https://doc.dpdk.org/guides/prog_guide/ring_lib.html |
| "`rte_eal_init()`: initializes EAL, maps NICs, binds drivers" | Probes devices already bound; binding is done beforehand with `dpdk-devbind.py` | https://doc.dpdk.org/guides/linux_gsg/linux_drivers.html |
| "DPDK for <1 µs latency ..."; AF_XDP "Latency ~1–5 µs"; RDMA "~1–2 µs on InfiniBand, ~2–5 µs on RoCE" | Figures removed or reduced to "a few microseconds, order of magnitude"; the DPDK/io_uring choice stated by mechanism | no source for the figures |
| AF_XDP: `XDP_REDIRECT` | "(into an `XSKMAP`)"; zero-copy needs driver support, otherwise copy mode | https://docs.kernel.org/networking/af_xdp.html (`XSKMAP`, `XDP_COPY` and `XDP_ZEROCOPY` bind flags) |
| "the CQ polling loop must run on a dedicated core" | Busy-poll with `ibv_poll_cq` or wait on a completion channel | https://man7.org/linux/man-pages/man3/ibv_create_comp_channel.3.html |
| "RoCE ... requires PFC and ECN for losslessness" | "normally deployed on a lossless traffic class (PFC) with ECN-based congestion control" | not confirmed against a primary source; softened |
| Receive buffer "for high throughput set 16–128 MB" | Size it from rate × stall time; unprivileged requests are capped at `rmem_max` | https://man7.org/linux/man-pages/man7/socket.7.html |
| "`SO_REUSEPORT` ... enables multi-threaded accept without a lock" | Linux 3.9; each thread gets its own listening socket | socket(7) |
| FlatBuffers "zero-copy access via pointer casting" | Through generated accessors; verify untrusted buffers first | FlatBuffers C++ guide (`docs/source/languages/cpp.md` in https://github.com/google/flatbuffers) |
| Cap'n Proto "schema evolution via field IDs" | "numbered field ordinals (`@0`, `@1`)" | https://capnproto.org/language.html |
| "network byte order via `htonl` / `__builtin_bswap32`" | Added `std::endian` (C++20), `std::byteswap` (C++23), and reading fields with `memcpy` or `bit_cast` instead of a pointer cast | https://en.cppreference.com/w/cpp/numeric/byteswap |

Checked and found correct: the kernel doubles `SO_RCVBUF` (socket(7)); the huge-page sysfs path;
UMEM with fill and completion rings and rx/tx rings (af_xdp); `ibv_post_send` / `ibv_poll_cq`.

Read but not re-fetched (left as written): `ethtool -X eth0 equal N`; the RDMA object names (CQ, QP,
PD, MR); SBE.

## references/concurrency-architecture.md

Depth: full check of the formulas, the library and compiler statements; the architecture guidance
(threading models, backpressure, determinism, coroutines) was read through and is the author's.

| Was | Now | Source |
|---|---|---|
| "At p = 0.95, n = 64: S = 12.7×" | 15.4× (1 / (0.05 + 0.95/64) = 15.42); the 20× cap that follows was already right | arithmetic from the formula on the line above |
| "`std::for_each(std::execution::par_unseq, ...)`" with no conditions | C++17 parallel algorithms; libstdc++ needs TBB and `-ltbb`; libc++ 23 does not define `__cpp_lib_parallel_algorithm`; callable must not race, and with `par_unseq` must not lock or allocate | https://gcc.gnu.org/onlinedocs/libstdc++/manual/status.html (Note 3); test program on `g162` (macro 201603) and `clang2310 -stdlib=libc++` (macro absent); https://en.cppreference.com/w/cpp/algorithm/execution_policy_tag_t |
| "`std::async(std::launch::async, f)` spawns a thread (may pool) ... pool overhead exceeds the benefit for sub-µs tasks" | "as if on a new thread"; the destructor of a future from `std::async` blocks; the µs figure removed | https://en.cppreference.com/w/cpp/thread/async |
| "Reduction patterns: horizontal sum `_mm256_hadd_ps` then `_mm_add_ss` on the extracted lower lane" (incomplete: that sequence does not sum eight lanes) | A complete recipe: add the upper half to the lower, fold the four lanes | compiled and run on GCC 16.2 with `-mavx` (sum of 1..8 = 36) |
| "Vectorization prerequisites: known trip count ... no calls inside the loop" | A trip count computable before the loop starts; no calls the compiler cannot inline or vectorize; `__restrict__` marked as an extension | https://llvm.org/docs/Vectorizers.html ; https://gcc.gnu.org/onlinedocs/gcc/Loop-Specific-Pragmas.html (`#pragma GCC ivdep`) |
| "Scatter/gather ... costs ~20 cycles vs a sequential load" | "costs far more than a contiguous vector load" | no source for the figure |
| CUDA: "H→D copy ~5-20 µs", "kernel-launch overhead ~5 µs alone" | Fixed cost per call plus per-byte cost; "on the order of microseconds; measure" | no source for the figures |
| "Contended atomics ... (~100+ ns and climbing with core count)"; "tasks must amortize scheduling (~µs)" | Mechanism without the figures | no source for the figures |
| "pool size ≈ ... cores × (1 + wait/serve)" | "cores × (1 + wait time/compute time)" | wording (the usual statement of the sizing rule) |
| "`unordered_map` iteration order is a nondeterminism source across runs/platforms" | Unspecified order; differs between standard libraries, and between runs when keys are addresses or the hash is seeded | https://en.cppreference.com/w/cpp/container/unordered_map |
| "`tbb::parallel_for(..., [&](auto& r){...})`", "Intel TBB" | `const auto& r` (the body receives the range by const reference); "oneTBB" | https://uxlfoundation.github.io/oneTBB/ |

Checked and found correct: Amdahl's formula and the 20× limit for a 5% serial fraction; Gustafson's
formula; Little's law example (10k items at 1k/s = 10 s); CoDel sheds by time in queue (RFC 8289,
"sojourn time"); `#pragma GCC ivdep`, `#pragma clang loop vectorize(enable)`;
`#pragma omp parallel for schedule(dynamic, chunk)` and `reduction(+:sum)`; `-ffast-math` trades
reproducibility; coroutines are C++20.

Not confirmed, left as the author's guidance: the six threading models and their trade-offs; the
"no stage more than ~2× slower" pipeline rule; CUDA API names (`__global__`, `cudaMalloc`,
`cudaMemcpy`, `cudaMallocHost`) were read but not re-fetched.

## references/architecture-patterns.md

Depth: read through line by line; the checkable statements (language, CMake, package managers,
exception cost) were verified; the patterns and boundary advice are the author's design guidance.

| Was | Now | Source |
|---|---|---|
| "`class OrderRepository { virtual std::expected<Order, Err> find(OrderId) = 0; };`" (private member, no virtual destructor) | `struct` with a defaulted virtual destructor, tagged C++23 for `std::expected` | compiled and run with an implementation and `and_then` on GCC 16.2, Clang 23.1 with libc++, MSVC 19.51 (`-std=c++23` / `/std:c++latest`, warnings as errors) |
| "`target_link_libraries(domain PUBLIC \"\")` is the aspiration" | "no `target_link_libraries` entry for the domain target beyond the standard library" (the quoted call is not a meaningful CMake idiom) | https://cmake.org/cmake/help/latest/command/target_link_libraries.html |
| Exceptions: "near-zero on the non-throwing path ..., but *microseconds* and a global lock (in common runtimes) when thrown ... never across ... thread joins" | No instructions on the non-throwing path (tables cost size); a throw is orders of magnitude slower than a return; the process-wide lock belongs to older glibc/libgcc (glibc 2.35 added `_dl_find_object`); an exception leaving a thread function calls `std::terminate`; pointers to exception-safety.md and compiler-internals.md | glibc 2.35 NEWS ("The function _dl_find_object has been added. In-process unwinders can use it"); https://en.cppreference.com/w/cpp/thread/thread |
| "even before C++26 contract syntax" | "the contract syntax of the C++26 draft (`pre`, `post`, `contract_assert`; GCC 16 only so far)" | `kit/.claude/skills/cpp-standards/references/cpp26.md` |
| "C++20 modules ...: real isolation, faster builds" | "potentially faster builds (measure)"; CMake 3.28, Ninja generators, GCC 14, Clang 16, MSVC toolset 14.34 | https://cmake.org/cmake/help/latest/manual/cmake-cxxmodules.7.html |
| "vcpkg/Conan with lockfiles" | A vcpkg manifest with a `builtin-baseline` (vcpkg has no lockfile) or a Conan lockfile | https://learn.microsoft.com/en-us/vcpkg/users/versioning ; https://docs.conan.io/2/tutorial/versioning/lockfiles.html |
| "ODR violations - silent UB, the worst failure class" | "ill-formed with no diagnostic required, so silently undefined behaviour" | https://en.cppreference.com/w/cpp/language/definition |

Added at the top: the repo's error strategy, layout and build system win; pointers to
`cpp-build-tooling` and `cpp-testing`.

Checked and found correct: `std::expected` and `and_then` are C++23; `inline namespace` for
versioning; PIMPL and C facade as ABI techniques.

Not confirmed, left as the author's guidance: the enterprise-pattern table, the service-extraction
criteria, the CI-gate list.

## references/distributed-systems.md

Depth: read through with spot checks. The file is conceptual; no language or tool claims of the
high-risk kinds. Nothing in it was found wrong.

| Was | Now | Source |
|---|---|---|
| Raft cost "1 RTT best case" | "one round trip from the leader to a majority at best" | D. Ongaro and J. Ousterhout, "In Search of an Understandable Consensus Algorithm" (https://raft.github.io/raft.pdf) |
| SBE "Fixed-layout, nanosecond codec"; JSON "Human-readable, slow" | "fields read in place at fixed offsets"; "text parsing on every message" | performance words without a source replaced by the mechanism |

Added at the top: the named results are summarized, not derived; read the papers before relying on
a detail.

Spot-checked and found correct: joint consensus for Raft membership changes (Raft paper); gRPC
deadline propagation (https://grpc.io/docs/guides/deadlines/); protobuf field numbers must not be
reused (https://protobuf.dev/programming-guides/proto3/); hedging with idempotency.

Not checked against a source: CAP and PACELC statements, CRDT and saga rows, fencing tokens, the
resiliency order, W3C traceparent. They match the usual statements of these results.

## references/database-internals.md

Depth: read through line by line; the PostgreSQL statements were checked against its documentation,
the engine classifications against each project's own documentation. The rest is conceptual.

| Was | Now | Source |
|---|---|---|
| "B+-tree (Postgres, InnoDB, LMDB): in-place pages ... (write amplification via page rewrites and WAL)" | LMDB called out as the exception: copy-on-write pages and no write-ahead log; "Postgres indexes" | http://www.lmdb.tech/doc/ ("Unlike other well-known database mechanisms which use either write-ahead transaction logs or append-only data writes") |
| "Snapshot / Repeatable Read (write skew allowed ...)" | "Snapshot Isolation (what PostgreSQL calls Repeatable Read ...)"; serialization failures named by SQLSTATE 40001; a note that level names differ between engines | https://www.postgresql.org/docs/current/transaction-iso.html |
| "even MVCC engines take row/predicate locks on writes" | "row locks on writes" (PostgreSQL's predicate locks belong to Serializable and do not block) | same page |
| "tiered: the reverse" | "tiered (RocksDB's \"universal\")" | https://github.com/facebook/rocksdb/wiki/Compaction |
| "fsync ... (~100 µs NVMe to ~ms cloud disks)" | "tens of microseconds on fast NVMe to milliseconds on network-attached disks; measure the device" | no source for the figure; labelled |
| "thousands of single-row autocommits is the classic 100× slowdown" | "pays one log flush per row instead of one per batch" | no source for the figure |
| Index types listed as general | "(PostgreSQL's index types; other engines differ.)" | https://www.postgresql.org/docs/current/indexes-types.html |

Checked and found correct: PostgreSQL is one process per connection
(https://www.postgresql.org/docs/current/connect-estab.html); Read Committed allows non-repeatable
reads; SSI in PostgreSQL; leveled compaction minimizes space amplification at the cost of write
amplification (RocksDB wiki); WAL principle (https://www.postgresql.org/docs/current/wal-intro.html).

Not checked against a source: ARIES phases, buffer-pool policies (LRU-K, CLOCK, 2Q), execution
models, the application-architecture advice.

## references/algorithms-for-architects.md

Depth: read through line by line; every formula and quoted figure was recomputed or checked against
the original paper.

| Was | Now | Source |
|---|---|---|
| Bloom filter "~10 bits/key, k hashes; FP rate (1−e^{−kn/m})^k, tune ~1%" | Variables defined; optimum k = (m/n) ln 2; about 9.6 bits/key and k = 7 for 1% | recomputed: −ln(0.01)/(ln 2)² = 9.585; (1−e^{−0.7})^7 = 0.0082 at 10 bits/key |
| Power-of-two-choices "exponentially better max load than random" | The actual bounds: about ln n / ln ln n with one choice, ln ln n / ln 2 with two | M. Mitzenmacher, A. Richa, R. Sitaraman, "The Power of Two Random Choices: A Survey of Techniques and Results" (2001) |
| HyperLogLog "~1.5 KB for ±2% at billions" | "typical error of 2% at cardinalities beyond 10^9", cited | P. Flajolet et al., "HyperLogLog: the analysis of a near-optimal cardinality estimation algorithm" (2007), abstract |
| "W-TinyLFU ... is the production default for high hit rates under scans" | Described as the policy of the Caffeine cache, with its LRU window | https://github.com/ben-manes/caffeine/wiki/Efficiency |
| "only K/N keys move"; "Virtual nodes (100-200/server)" | "about K/N keys (K keys, N nodes)"; "on the order of a hundred per server is a common choice" | wording; the virtual-node count is a convention, not a fact |

Added: a pointer to `principal-dsa-cpp` and `cpp-stl` for implementations.

Checked and found correct: "Bloom @ 1% FP over 1B keys = 1.2 GB" (9.585 bits x 10^9 = 1.198 GB);
token bucket and leaky bucket; reservoir sampling uses O(k) memory; Count-Min sketch in TinyLFU
(Caffeine wiki); Lamport and vector clocks; Space-Saving and Misra-Gries for top-K.

Not checked against a source: Snowflake-style ids, HNSW/IVF, t-digest, the complexity thresholds
(rules of thumb).

## references/leetcode-session-format.md

Depth: full read; it is a format description with three checkable items.

| Was | Now | Source |
|---|---|---|
| "west-const" | "east-const" (matches the corrected name in code-style-and-doctrine.md) | see code-style above |
| "a concurrency-aware variant using `std::atomic`, lock-free structures, or `std::execution::par_unseq`" | `std::execution::par`, with the restriction on `par_unseq` stated | https://en.cppreference.com/w/cpp/algorithm/execution_policy_tag_t |
| No pointer to the kit's library and algorithm skills | Added pointers to `cpp-stl` and `principal-dsa-cpp` | kit layout |

Left for the maintainer: session rule 2 ("wait for the answer") and SKILL.md's "never withhold a
concrete answer while waiting for clarification" pull in different directions; both were kept.

## assets/*.md

Depth: full read of the three files (adr-template.md, design-review-checklist.md,
latency-budget-template.md). No change was needed.

Checked and found correct: the M/M/1 wait formula in the budget template (S·ρ/(1−ρ) is the mean
wait in the queue); Little's Law; "p99(total) ≠ Σ p99(hop)"; the coordinated-omission note; the
clock advice. The checklists contain no command and nothing that conflicts with the kit's rules.

## scripts/*.sh

Depth: every line read; all three pass `bash -n`; `new-cpp-project.sh` was run in a scratch
directory and its generated C++ compiled; the `perf-triage.sh` parser was run on a sample of perf's
CSV format. `perf-triage.sh` and `sanitizer-matrix.sh` themselves could not be run here (no Linux
perf, no local compiler).

Safety review against the kit's rules: no script calls git, `sudo`, a package manager or an install
target; none changes a system setting. Two things were fixed:

| File | Was | Now | Source |
|---|---|---|---|
| perf-triage.sh | Header told the reader to run `sudo sysctl kernel.perf_event_paranoid=1`; the error message said "set it to 1" | Says the script changes no setting and that `perf_event_paranoid` is an administrator's decision | `kit/.claude/braniac/BRANIAC.md` (no `sudo`; machine-wide state is the user's call) |
| perf-triage.sh | Wrote to a `mktemp` file in the system temp directory and deleted it on exit | Writes `./.perf-triage/perf-stat.<pid>.csv` (or `$OUTDIR`), keeps it, deletes nothing | kit rule: no deletion outside build directories |
| perf-triage.sh | Matched event names exactly, so every value was `n/a` for an unprivileged user: perf then names events `cycles:u` | Strips the `:u` style modifier and the `cpu_core/.../` PMU prefix before comparing | perf-stat(1) CSV format; tested on a sample file with `cycles:u`, `cpu_core/branches/` and a `<not supported>` line |
| perf-triage.sh | Thresholds printed as facts ("~15-20 cycles each") | Header says they are rules of thumb; wording softened | not sourced |
| sanitizer-matrix.sh | `MSAN=1` with `CXX=g++` produced a build failure | Detects a non-Clang compiler and prints that MemorySanitizer is Clang-only | https://clang.llvm.org/docs/MemorySanitizer.html ; GCC Instrumentation Options (no `-fsanitize=memory`) |
| sanitizer-matrix.sh | "Sanitizers cost 2x-10x runtime" | The per-tool figures from the Clang documentation | see debugging-sanitizers above |
| new-cpp-project.sh | `cmake_minimum_required(VERSION 3.20)` with a `CMakePresets.json` of schema `"version": 3` | 3.21 (schema version 3 needs CMake 3.21) | https://cmake.org/cmake/help/latest/manual/cmake-presets.7.html |
| new-cpp-project.sh | Any project name accepted, although it becomes a C++ namespace (`my-app` generated code that does not compile) | Name must be letters, digits and underscores, not starting with a digit | tested: `bad-name` and `9x` are rejected |
| new-cpp-project.sh | GCC/Clang warning flags passed unconditionally | `if(MSVC)` branch with `/W4 /permissive-` | `BRANIAC.md` "Commands" |
| new-cpp-project.sh | Comments: "`-fno-omit-frame-pointer` ... cost is ~1%"; "`-Wdouble-promotion` ... kills vectorisation"; "`noexcept` ... lets the optimiser drop the exception tables" | "costs one register"; "widens the arithmetic"; "callers need no unwind path around the call" | figures and claims without a source removed |
| new-cpp-project.sh | `cmake --build ... -j` | `--parallel` (as in `BRANIAC.md`), `ctest --output-on-failure` | `BRANIAC.md` "Commands" |

Checked: the generated `demo_proj` sources (library, app, test, benchmark) compile with GCC 16.2
and Clang 23.1 using the scaffold's own warning set plus `-Werror`; the app prints 10 and the test
exits 0; app and test also compile on MSVC 19.51 with `/W4 /WX`; `CMakePresets.json` parses as
JSON. Not checked: the CMake configure and build themselves (no CMake on this machine), the
sanitizer presets, and the `.clang-format` / `.clang-tidy` files against the tools.

---

## Summary

Code examples: four C++ blocks are published in the reviewed files (code-style canonical example,
SPSC queue, arena allocator, Google Benchmark baseline). All four were rewritten or corrected and
compile on GCC 16.2 and Clang 23.1 with `-Wall -Wextra -Wpedantic -Werror`; three also on MSVC
19.51 (`/W4 /WX /permissive-`; the canonical example additionally needs `/wd4324`, stated next to
it); the benchmark block was compiled against Google Benchmark but not linked. Three of the four
originals did not compile as published (two were fragments with undeclared names, one failed on
libc++).

Removed as unverifiable (no "unconfirmed" markers were left in the text; the statements were
removed or reworded to what is guaranteed): the 128-byte Apple cache line; Skylake and Zen 4 ROB
sizes; RDTSC "~5 cycles"; NUMA "+40-150 ns"; scatter/gather "~20 cycles"; CUDA copy and launch
times; GRO "50-200 µs"; DPDK, AF_XDP and RDMA latency figures; PREEMPT_RT "sub-100 µs" and
"multi-millisecond" figures; PGO/LTO "5-20%"; "100× slowdown" for autocommit; the `tsc_freq_khz`
sysfs path; "log-normal in I/O-bound systems"; TSan blind spots for `volatile` and SIMD; Helgrind
versus TSan comparisons; TCMalloc `LD_PRELOAD` for the current project; "ARM SVE segfault" on
misaligned loads; "RoCE requires PFC and ECN".

Remaining order-of-magnitude figures (cache latencies, branch misprediction, malloc, context switch,
syscall) are kept because they carry the teaching, and each file that has them now says at the top
that they are illustrations to be measured on the target.

For the maintainer to decide:

1. `SKILL.md` says "never hand-rolled wire formats"; networking-kernel-bypass.md describes a custom
   binary format.
2. The skill's house style (east const, ALL_CAPS constants, a comment on every line) differs from
   the kit's coding-style rule and `BRANIAC.md`. The text now says the repo and the kit's rules win
   and that the skill's style is for standalone teaching code; the style itself was kept.
3. leetcode-session-format.md asks to wait for the reader's answer; `SKILL.md` says never to
   withhold an answer.
4. `SKILL.md` is 364 lines after the additions (target: about 350).
5. `perf-triage.sh` now leaves its CSV in `./.perf-triage/` instead of a deleted temp file; the
   scaffold's `.gitignore` was extended to list that directory.

---

## Round 3 (2026-11-26)

Purpose: close every open item above. Each entry says what was done and the source. Sources were
fetched on 2026-11-26; PDFs were read as text with `pdftotext`. Short names used below:

- **Fog-M**: Agner Fog, "The microarchitecture of Intel, AMD and VIA CPUs", edition of 2026-05-23,
  https://www.agner.org/optimize/microarchitecture.pdf
- **Fog-C**: Agner Fog, "Optimizing software in C++", edition of 2026-09-10,
  https://www.agner.org/optimize/optimizing_cpp.pdf
- **Intel-ORM**: Intel 64 and IA-32 Architectures Optimization Reference Manual, volume 1, document
  248966-051US, October 2026, https://cdrdv2.intel.com/v1/dl/getContent/671488
- **uops**: https://uops.info/html-instr/ pages `XCHG_M64_R64`, `MFENCE`, `XADD_LOCK_M64_R64`,
  `CMPXCHG_LOCK_M64_R64`, `RDTSC`, `RDTSCP`, `PAUSE` (measured values for Skylake, Alder Lake-P,
  AMD Zen 4, and Haswell and Cascade Lake for `PAUSE`)
- **Dean**: J. Dean, LADIS 2009 keynote, slide "Numbers Everyone Should Know",
  https://www.cs.cornell.edu/projects/ladis2009/talks/dean-keynote-ladis2009.pdf ; the same list
  on https://norvig.com/21-days.html ("Approximate timing for various operations on a typical PC")
- **FlexSC**: Soares and Stumm, OSDI 2010, https://www.usenix.org/legacy/event/osdi10/tech/full_papers/Soares.pdf
- **Li**: Li, Ding and Shen, "Quantifying the Cost of Context Switch", ExpCS 2007,
  https://www.usenix.org/legacy/events/expcs07/papers/2-li.pdf
- **Mallacc**: Kanev, Xi, Wei and Brooks, ASPLOS 2017, https://www.samxi.org/papers/kanev_asplos2017.pdf
- **P2544**: https://www.open-std.org/jtc1/sc22/wg21/docs/papers/2022/p2544r0.html

### Maintainer decisions applied

| Item | What was done | Source |
|---|---|---|
| `license: Proprietary` | Removed from the `SKILL.md` header (now only `name` and `description`) | round-3 brief |
| House style: east const | Doctrine now says conventional `const int&` (NL.26), a repo's own convention wins. No published example used east const; `leetcode-session-format.md` no longer asks for it | `kit/.claude/rules/coding-style.md`; https://isocpp.github.io/CppCoreGuidelines/CppCoreGuidelines#rl-const |
| House style: ALL_CAPS constants | Doctrine now: ALL_CAPS for macros only (NL.9); constants are `snake_case`. The canonical example gained a named constant `iterations` | `coding-style.md`; Core Guidelines NL.9 |
| House style: a comment on every line | `SKILL.md` Contract B rule 1 is now "Comment the why, not the what", for teaching snippets and repo code alike; "uncommented code" left the refuse list; the Implementer role says "commented where the reason is not obvious". The canonical example, the SPSC queue and the arena allocator were rewritten with reason-only comments and recompiled | `kit/.claude/braniac/BRANIAC.md` "Comments and documentation" |
| Contradiction 1: "never hand-rolled wire formats" vs the custom binary format | Resolved in favour of the schema-based formats as the rule and the hand-rolled layout as a stated last resort: only when a measurement shows the schema formats miss the budget, with a version field, explicit byte order, a bounds-checked decoder and a fuzz target. Both `SKILL.md` (decision table) and `networking-kernel-bypass.md` now say this. Support: FlatBuffers ("Access the data directly without unpacking or parsing"), Cap'n Proto ("no encoding/decoding step") and SBE (the FIX Trading Community's low-latency encoding standard) already give in-place decoding, which is the only reason to hand-roll | https://flatbuffers.dev/ ; https://capnproto.org/ ; https://www.fixtrading.org/standards/sbe/ ; https://github.com/aeron-io/simple-binary-encoding |
| Contradiction 2: "wait for the reader's answer" vs "never withhold an answer" | Resolved in favour of not withholding: `SKILL.md` says to state the assumption and answer; the session format now invites the reader's approach and continues in the same reply (see leetcode-session-format below). `BRANIAC.md` asks to "carry on with the parts of the task that don't depend on" an open question, which is the same policy | `kit/.claude/braniac/BRANIAC.md` |
| `SKILL.md` length | 364 lines to 351 after the additions (persona paragraph, repeated explanations and the per-concept order paragraph were cut; no rule was dropped) | `wc -l` |
| "Operate as a Senior Principal ..." / "the operator has opted into HFT-grade engineering" | Persona framing replaced by the plain statement of level and by "on a declared latency-critical path" | kit writing rules |
| `perf-triage.sh` leaves its CSV in `./.perf-triage/` | Kept as is: writing inside the working directory and deleting nothing is what the kit's rules ask for. No decision needed | `BRANIAC.md` |

### Tables of numbers: every row sourced

`references/cpp-hot-path-semantics.md` (shared file; detail in the shared log) now carries the
cost table with source, hardware and year per row and a command block that measures the same
things. The other files point to it and quote only sourced figures:

| File | Was | Now | Source |
|---|---|---|---|
| hardware-substrate.md | Cache sizes and latencies as unlabelled ranges; "Alder Lake, Zen 4, Neoverse N2" as examples | A table for Skylake family, Zen 4, Zen 5 (size and load-to-use latency per level), the Intel figures for Skylake client and Ice Lake client, the memory-reference figure, and the commands (`lat_mem_rd`, `perf stat -d`) | Fog-M tables 11.2, 24.1, 25.1; Intel-ORM tables 2-16, 2-9; Dean; https://lmbench.sourceforge.net/man/lat_mem_rd.8.html ; perf-stat(1) |
| hardware-substrate.md | "a page walk is tens of cycles ... and hundreds when they are not" | Intel's wording (a first-level miss is "a very small penalty", walk length is variable, "hundreds of cycles" when the page tables left the LLC) and the ratio of events that gives the average on the target | Intel-ORM ("Large walk durations, of hundreds of cycles, are an indication that the page tables have been thrown out of the LLC"; `DTLB_LOAD_MISSES.WALK_DURATION / WALK_COMPLETED`) |
| hardware-substrate.md | "the reorder buffer holds a few hundred µops" | 224 entries on Skylake, 256 µops on Zen 3, 320 on Zen 4 | Fog-M sections 11.1, 23.8, 24.8 |
| hardware-substrate.md | Store forwarding "in a few cycles" | 4 cycles on Skylake for 32/64-bit operands, about 11 extra when forwarding fails | Fog-M section 11.13 |
| hardware-substrate.md | No misprediction figure | 15-20 cycles (Haswell to Skylake family), 15-18 (Zen 4), 15-25 (Zen 5) | Fog-M sections 3.8, 3.13 |
| hardware-substrate.md | "read the topology and node distances with `numactl --hardware`" | "list the nodes with `numactl --hardware`" (the man page says "Show inventory of available nodes"; it does not mention distances) and Intel MLC `--latency_matrix` for the latencies | https://man7.org/linux/man-pages/man8/numactl.8.html ; https://www.intel.com/content/www/us/en/developer/articles/tool/intelr-memory-latency-checker.html |
| latency-and-queueing.md | "Mechanical sympathy quick table" with unlabelled numbers | Every row has figure, hardware, year, source and the measuring command; the cross-NUMA row says no general figure exists and names the tool | Fog-M, Intel-ORM, Dean, Li, Mallacc, FlexSC; perf-bench(1) ("syscall basic", "sched pipe"); lmbench `lat_ctx` |
| latency-and-queueing.md | "Keep hot resources below ~70-80% utilization"; "beyond ρ ≈ 0.8 queue length grows sharply; design for ρ < 0.7" | The M/M/1 values themselves (response time 5× at 0.8, 10× at 0.9; E[N] 2.3, 4, 9, 19 at 0.7, 0.8, 0.9, 0.95) and "choose the ceiling from the curve and the SLO". `SKILL.md`'s decision table changed the same way | arithmetic from T = S/(1−ρ) and E[N] = ρ/(1−ρ) |
| latency-and-queueing.md | "~tens of GB/s per socket" memory bandwidth | "the machine's measured memory bandwidth (STREAM, bound to one node)". No measured vendor figure for a current server could be fetched (the STREAM top-20 list has no current 1-2 socket x86 entry) | https://www.cs.virginia.edu/stream/top20/Bandwidth.html |
| latency-and-queueing.md | Example budget tables | Header note: they are invented examples of the format, not measurements | - |
| memory-and-ownership.md | `shared_ptr` "tens of cycles uncontended" | Locked read-modify-write latency 18 cycles (Skylake), 8-9 (Zen 4) | uops |
| memory-and-ownership.md | "`malloc` fast path tens of nanoseconds" | 18-20 cycles for TCMalloc's thread-cache fast path with cache hits on Haswell; the miss has no bound | Mallacc section 3 ("can take 18-20 cycles, assuming cache hits") |
| memory-and-ownership.md | Pointer chase "order of 100 ns" | 100 ns in Dean's 2009 list; measure with `lat_mem_rd` | Dean |
| memory-and-ownership.md | NUMA "often quoted as 1.5-2×" | Removed; "measure it (`mlc --latency_matrix`)" | no primary figure found; Intel MLC page |
| memory-and-ownership.md | "a known production incident class" (`shared_ptr` destruction on a latency thread) | Phrase removed; the mechanism and the remedy stay | not checkable |
| memory-and-ownership.md | Per-thread heaps "removes allocator lock contention and false sharing of heap metadata" | "the common case takes no shared lock" | TCMalloc and jemalloc documentation already cited in round 2 |
| memory-and-ownership.md | "External fragmentation ... arenas eliminate it" | "a monotonic arena has none inside its region, because nothing is freed individually" | follows from the mechanism |
| memory-and-ownership.md | `heaptrack ./binary` (not checked before) | Checked, unchanged | https://github.com/KDE/heaptrack (README: `heaptrack <your application and its parameters>`) |
| performance-engineering.md | `RDTSC` "tens of cycles"; `clock_gettime` "tens of nanoseconds" | `RDTSC` one per 25 cycles (Skylake), 26 (Alder Lake P-core), 35 (Zen 4); `RDTSCP` 32, 33, 65. `clock_gettime`: no figure, "at least the `RDTSC` it is built on; measure" | uops; https://man7.org/linux/man-pages/man7/vdso.7.html |
| concurrency-memory-model.md | Uncontended mutex "tens of nanoseconds" | 25 ns in Dean's list (machine not named) plus the futex(7) mechanism | Dean; https://man7.org/linux/man-pages/man7/futex.7.html ("occurs entirely in user space for the noncontended case") |
| code-style-and-doctrine.md | Misprediction "on the order of 15-20 cycles"; `shared_ptr` "tens of cycles each" | The Fog-M and uops figures with the hardware named, and the `perf stat` command | Fog-M; uops |
| event-driven-realtime.md | Busy-wait "tens of nanoseconds to react" | No figure: "one loop iteration plus the transfer of the cache line that changed" | no source for a figure |
| networking-kernel-bypass.md | RDMA one-sided operations "a few microseconds" | No figure: depends on fabric and message size, measure | no source for a figure |
| database-internals.md | fsync "tens of microseconds on fast NVMe to milliseconds on network-attached disks" | No figure; the tools that measure it (`pg_test_fsync`, `fio --fsync=1`) | https://www.postgresql.org/docs/current/pgtestfsync.html ; https://fio.readthedocs.io/en/latest/fio_doc.html (`fsync=int`) |

### Code examples after the style change

Recompiled through Compiler Explorer with `-Wall -Wextra -Wpedantic -Werror -pthread` (GCC 16.2,
Clang 23.1) and `/W4 /WX /permissive- /EHsc` (MSVC 19.51):

- code-style-and-doctrine.md canonical example (C++20): GCC and Clang ok, ran, exit 0. MSVC stops
  at C4324 for the over-aligned type, as the text next to it already says.
- concurrency-memory-model.md SPSC queue (C++17): ok on all three.
- memory-and-ownership.md arena (C++17): ok on all three.

### Items listed above as "not confirmed", "read through", "spot-checked" or "left as written"

Each row is one item from the per-file lists of rounds 1 and 2. "Kept" means the statement was
matched to the source named and stays as it was.

| File | Item | Result | Source |
|---|---|---|---|
| concurrency-memory-model.md | Work-stealing description | Rewritten to the published mechanism: the owner pushes and pops at the bottom of its deque, a thief takes from the top of a random victim's; "Intel TBB ... implements this correctly" became "oneTBB's scheduler works this way" | Blumofe and Leiserson, JACM 46(5), 1999; Chase and Lev, SPAA 2005; https://uxlfoundation.github.io/oneTBB/main/tbb_userguide/How_Task_Scheduler_Works.html |
| concurrency-memory-model.md | "exponential backoff for high contention" | Kept, with the source and the reason to bound a spin by time: one `PAUSE` is 9 cycles on Haswell, 141 on Skylake, 65 on Zen 4 | Intel-ORM, example "Contended Locks with Increasing Back-off" ("the number of PAUSE instructions are increased by a factor of 2 until some MAX_BACKOFF is reached"); uops |
| concurrency-memory-model.md | (added) | `std::atomic<T>::is_always_lock_free` (C++17) and `wait`/`notify_one`/`notify_all` (C++20) | https://en.cppreference.com/w/cpp/atomic/atomic/is_always_lock_free ; https://en.cppreference.com/w/cpp/atomic/atomic/wait |
| memory-and-ownership.md | Allocation-strategy table, fragmentation advice, "known production incident class" | Table kept (design guidance; its factual cells were already sourced in round 2); the two unsourced claims in it and in the fragmentation list were reworded, the incident remark removed (see the table above) | - |
| debugging-sanitizers.md | "`-g -O1` for debuggable builds"; "`-O0` is too slow for race reproduction" | Replaced by what the manuals say: `-Og` for the edit-compile-debug cycle; `-O1` or higher and `-fno-omit-frame-pointer` for sanitizer builds. The `-O0` claim was removed | https://gcc.gnu.org/onlinedocs/gcc/Optimize-Options.html ("-Og should be the optimization level of choice for the standard edit-compile-debug cycle"); https://clang.llvm.org/docs/AddressSanitizer.html ; https://clang.llvm.org/docs/ThreadSanitizer.html |
| hardware-substrate.md | Cache and DRAM latencies; named microarchitectures | Sourced (table above); the cores named are now the ones the sources measured | Fog-M, Intel-ORM |
| latency-and-queueing.md | Budget tables, the 70-80% rule, memory bandwidth | See the table above | - |
| event-driven-realtime.md | `/proc/irq/N/smp_affinity_list` | Kept; added that `smp_affinity` is the bitmask form and that `irqbalance` leaves banned IRQs alone | https://docs.kernel.org/core-api/irq/irq-affinity.html ; `irqbalance.1` in https://github.com/Irqbalance/irqbalance |
| event-driven-realtime.md | `PTHREAD_PRIO_INHERIT` | Kept | https://man7.org/linux/man-pages/man3/pthread_mutexattr_getprotocol.3p.html ; https://docs.kernel.org/locking/pi-futex.html |
| event-driven-realtime.md | `cyclictest` named as the measuring tool | Replaced by the kernel's documented tools: `rtla timerlat`, `rtla osnoise`, the `hwlat` tracer. No page describing what `cyclictest` measures could be fetched (its man page says only "High resolution test program") | https://docs.kernel.org/tools/rtla/rtla.html ; https://docs.kernel.org/trace/osnoise-tracer.html ; https://docs.kernel.org/trace/hwlat_detector.html |
| event-driven-realtime.md | (added) | Ways to pre-fault: `MAP_POPULATE`, `MADV_POPULATE_WRITE` (Linux 5.14), `MCL_ONFAULT` (Linux 4.4) and what each does | mmap(2), madvise(2), mlock(2) on man7.org |
| networking-kernel-bypass.md | `ethtool -X eth0 equal N` | Kept | https://man7.org/linux/man-pages/man8/ethtool.8.html ("spread flows evenly between the first N receive queues") |
| networking-kernel-bypass.md | RDMA object names (CQ, QP, PD, MR) | Kept | ibv_create_cq(3), ibv_create_qp(3), ibv_alloc_pd(3), ibv_reg_mr(3) on man7.org |
| networking-kernel-bypass.md | "RoCE ... normally deployed on a lossless traffic class (PFC) with ECN-based congestion control" (softened in round 2) | Now the sourced statement: RoCEv2 over UDP/IP (port 4791) "relies on Priority-based Flow Control (PFC) to enable a drop-free network"; DCQCN as the ECN-based remedy for PFC's side effects | Zhu et al., SIGCOMM 2015, https://conferences.sigcomm.org/sigcomm/2015/pdf/papers/p523.pdf ; NVIDIA RoCE documentation for the port |
| networking-kernel-bypass.md | SBE | Kept | https://www.fixtrading.org/standards/sbe/ ; https://github.com/aeron-io/simple-binary-encoding |
| networking-kernel-bypass.md | (added) | `SO_BUSY_POLL` (Linux 3.11), `net.core.busy_read`, `net.core.busy_poll` | https://man7.org/linux/man-pages/man7/socket.7.html ; https://docs.kernel.org/admin-guide/sysctl/net.html |
| concurrency-architecture.md | The six threading models | Kept as design guidance; the checkable parts were checked and three statements changed: "Scales linearly until skew" became "scales with the number of shards until the load is skewed"; the "~2× slower" pipeline rule became the statement that the slowest stage sets the throughput; "The high-end server architecture" was replaced by Seastar's own description | https://seastar.io/shared-nothing/ ("runs one application thread per core, and depends on explicit message passing") |
| concurrency-architecture.md | Pool size "cores × (1 + wait time/compute time)" | Kept with its derivation (a task that waits W per C of computing uses a core for C/(W+C) of the time) and called a starting point. The usual citation is a book (Goetz et al., "Java Concurrency in Practice", section 8.2) that could not be fetched, so it is not cited | arithmetic |
| concurrency-architecture.md | "oversubscription is a silent p99 killer" | Reworded to the mechanism (several pools each sized for the whole machine oversubscribe it) | - |
| concurrency-architecture.md | CUDA API names | Kept; `cudaMemcpy` marked synchronous and `cudaMallocHost` described as page-locked host memory | https://docs.nvidia.com/cuda/cuda-programming-guide/02-basics/intro-to-cuda-cpp.html |
| architecture-patterns.md | Enterprise-pattern table | Checked row by row. Repository, anti-corruption layer, strangler fig, idempotent consumer: kept. Unit of Work: the row described an RAII transaction guard; it now says so and adds what Fowler's pattern also does. Outbox: "the only atomic state+event" removed; added that the relay may publish twice. Sidecar/ambassador: split by what each does | https://martinfowler.com/eaaCatalog/repository.html ; https://martinfowler.com/eaaCatalog/unitOfWork.html ; https://martinfowler.com/bliki/StranglerFigApplication.html ; Evans, DDD Reference (Anticorruption Layer); https://microservices.io/patterns/data/transactional-outbox.html ("The Message relay might publish a message more than once") ; https://microservices.io/patterns/communication-style/idempotent-consumer.html ; Burns and Oppenheimer, HotCloud 2016, sections 4.1 and 4.2 |
| architecture-patterns.md | Clean/hexagonal rule | Kept, attributed | https://blog.cleancoder.com/uncle-bob/2012/08/13/the-clean-architecture.html ("source code dependencies can only point inwards") ; https://alistair.cockburn.us/hexagonal-architecture |
| architecture-patterns.md | Compile-time ports "zero dispatch cost, full inlining" | "no dispatch at run time, and the calls can be inlined" | wording: inlining is not guaranteed |
| architecture-patterns.md | "C API facade (the only truly portable ABI)" | Replaced by the Core Guidelines rule | https://isocpp.github.io/CppCoreGuidelines/CppCoreGuidelines (I.26: "If you want a cross-compiler ABI, use a C-style subset") |
| architecture-patterns.md | Physical design, "a 40-minute build changes team behavior more than most design choices" | Lakos cited by book; the build-time remark removed; `cmake --graphviz=`, include-what-you-use and `target_precompile_headers` (CMake 3.16) named with what each does | https://www.informit.com/store/large-scale-c-plus-plus-volume-i-process-and-architecture-9780201717068 ; https://cmake.org/cmake/help/latest/manual/cmake.1.html ; https://include-what-you-use.org/ ; https://cmake.org/cmake/help/latest/command/target_precompile_headers.html |
| architecture-patterns.md | CI-gate list, "ABI-compliance checker" | Kept; the two tools that do it named | https://sourceware.org/libabigail/manual/abidiff.html ; https://lvc.github.io/abi-compliance-checker/ |
| architecture-patterns.md | Service-extraction criteria | Kept, with the source that states the same properties | https://martinfowler.com/articles/microservices.html ; https://martinfowler.com/bliki/MonolithFirst.html |
| distributed-systems.md | CAP and PACELC | Kept | Gilbert and Lynch 2002; Brewer 2012; Abadi 2012 |
| distributed-systems.md | "Exactly-once delivery does not exist" | Reworded to what can be shown (a retry after a timeout may duplicate) and to what Kafka's documentation claims for its own exactly-once | https://kafka.apache.org/43/design/design/ ("Exactly-once delivery for other destination systems generally requires cooperation with such systems") |
| distributed-systems.md | Fencing tokens; TrueTime | Kept, each with one clause of detail | https://martin.kleppmann.com/2016/02/08/how-to-do-distributed-locking.html ; Corbett et al., OSDI 2012 |
| distributed-systems.md | Raft row | Cost now quotes the paper | https://raft.github.io/raft.pdf ("a single round of RPCs to a majority of the cluster") |
| distributed-systems.md | CRDT and LWW row; saga row | Kept; LWW cost now quotes the CRDT report; the saga cost corrected: what a saga gives up is isolation, and 2PC's blocking is stated | Shapiro et al., INRIA RR-7687 ("at the cost of losing concurrent updates"); Garcia-Molina and Salem 1987; Gray and Lamport, "Consensus on Transaction Commit" ("blocks if the coordinator fails") |
| distributed-systems.md | gRPC "deadline propagation" | Corrected for C++: propagation to child calls has to be enabled explicitly | https://grpc.io/docs/guides/deadlines/ ("In some languages this behavior needs to be explicitly enabled (e.g. C++)") |
| distributed-systems.md | Retries, retry budget, hedging | Kept, with gRPC's mechanisms and the SRE book's budgets | https://grpc.io/docs/guides/retry/ ; https://github.com/grpc/proposal/blob/master/A6-client-retries.md ; https://sre.google/sre-book/handling-overload/ |
| distributed-systems.md | protobuf evolution | Kept; `reserved` and the 3.5 unknown-field behaviour added | https://protobuf.dev/programming-guides/proto3/ ; protobuf v3.5.0 release notes |
| distributed-systems.md | Resiliency order | Kept; circuit-breaker states named | https://martinfowler.com/bliki/CircuitBreaker.html ; https://sre.google/sre-book/addressing-cascading-failures/ |
| distributed-systems.md | W3C traceparent, OpenTelemetry C++, RED | Kept; RED corrected to "per service" and USE added; "debugged by folklore" replaced by a plain sentence | https://www.w3.org/TR/trace-context/ ; https://opentelemetry.io/docs/languages/cpp/ ; https://grafana.com/blog/2018/08/02/the-red-method-how-to-instrument-your-services/ ; https://www.brendangregg.com/usemethod.html |
| distributed-systems.md | (added) | A "Sources" section listing every publication the file rests on | as listed there |
| database-internals.md | "B+-tree (Postgres indexes, InnoDB, LMDB)" | "B-tree family": all three call their structure a B-tree in their own documentation; InnoDB's clustering on the primary key added | https://www.postgresql.org/docs/current/indexes-types.html ; https://dev.mysql.com/doc/refman/8.4/en/innodb-index-types.html ; `lmdb.h` ("LMDB is a Btree-based database management library") |
| database-internals.md | LSM description; "compaction stalls are the classic LSM p99 incident" | Kept; the stall claim replaced by RocksDB's documented write stalls; Bloom filter per SST file | O'Neil et al. 1996; https://github.com/facebook/rocksdb/wiki/RocksDB-Overview ; https://github.com/facebook/rocksdb/wiki/Write-Stalls ; https://github.com/facebook/rocksdb/wiki/RocksDB-Bloom-Filter |
| database-internals.md | Leveled versus tiered compaction | Now RocksDB's own two sentences | https://github.com/facebook/rocksdb/wiki/Compaction |
| database-internals.md | ARIES phases | Kept, with the citation | Mohan et al., ACM TODS 17(1), 1992 |
| database-internals.md | Group commit, O_DIRECT, fsync, torn writes | Kept; added the directory `fsync` and the wording of open(2) on alignment | https://www.postgresql.org/docs/current/wal-intro.html ; https://www.postgresql.org/docs/current/runtime-config-wal.html ; open(2), fsync(2) on man7.org |
| database-internals.md | Buffer-pool policies (LRU-K, CLOCK, 2Q) | Kept; PostgreSQL's clock sweep and ring buffers added | O'Neil, O'Neil and Weikum 1993; Johnson and Shasha, VLDB 1994; `src/backend/storage/buffer/README` in the PostgreSQL source |
| database-internals.md | Write-skew example attributed to nobody | Attributed to Cahill et al. (as cited by Ports and Grittner); SSI described in the paper's terms | https://arxiv.org/abs/1208.4179 |
| database-internals.md | Deadlock detection "waits-for graph + victim abort" | PostgreSQL's documented behaviour (`deadlock_timeout`, abort of one transaction, consistent lock order) | https://www.postgresql.org/docs/current/explicit-locking.html ; https://www.postgresql.org/docs/current/runtime-config-locks.html |
| database-internals.md | Index types and the leftmost-prefix rule | "Bloom/BRIN: big-scan filters" corrected (BRIN: physically correlated columns; `bloom`: an extension for equality on column combinations); GIN described as the documentation does; PostgreSQL 18 skip scan and the visibility-map caveat of index-only scans added | https://www.postgresql.org/docs/current/indexes-types.html ; https://www.postgresql.org/docs/current/bloom.html ; https://www.postgresql.org/docs/current/indexes-multicolumn.html ; https://www.postgresql.org/docs/release/18.0/ ; https://www.postgresql.org/docs/current/indexes-index-only-scans.html |
| database-internals.md | Execution models; "(the C++ answer)" | Kept with citations; the aside removed | Graefe 1994; Boncz, Zukowski and Nes, CIDR 2005; https://www.postgresql.org/docs/current/jit-reason.html |
| database-internals.md | Application-architecture advice | Pool size now quotes the PostgreSQL wiki's formula; the OFFSET rule quotes the documentation; the rest kept | https://wiki.postgresql.org/wiki/Number_Of_Database_Connections ; https://www.postgresql.org/docs/current/queries-limit.html |
| database-internals.md | (added) | A "Sources" section | as listed there |
| algorithms-for-architects.md | Snowflake-style ids | Kept; the original bit layout added | https://github.com/twitter-archive/snowflake/tree/snowflake-2010 |
| algorithms-for-architects.md | HNSW/IVF | Kept; one clause each on what they are; "exact KNN doesn't scale" replaced by what an exact search does | https://arxiv.org/abs/1603.09320 ; https://github.com/facebookresearch/faiss/wiki/Faiss-indexes |
| algorithms-for-architects.md | t-digest | Kept | https://github.com/tdunning/t-digest |
| algorithms-for-architects.md | Space-Saving and Misra-Gries | Kept, with what each one answers | Metwally, Agrawal and El Abbadi, 2005; Misra and Gries, 1982 |
| algorithms-for-architects.md | Complexity thresholds ("~10^7 items") | The O(n²) threshold kept as arithmetic (10^10 steps at n = 10^5); the 10^7 figure removed in favour of "a measurement against the latency budget" | arithmetic |
| leetcode-session-format.md | "comment every line", "Fully commented", "east-const", "wait for the answer" | Brought in line with `SKILL.md` and the kit's rules (see "Maintainer decisions applied") | - |

### Low-latency additions (round-3 mandate)

- `references/cpp-hot-path-semantics.md`: the sourced cost table, the measuring commands, and the
  section "What costs time on a hot path, and how to see it" (shared log, R3.8).
- `references/event-driven-realtime.md`: pre-faulting calls; `rtla` and `hwlat` for latency
  measurement.
- `references/networking-kernel-bypass.md`: `SO_BUSY_POLL`.
- `references/concurrency-memory-model.md`: lock-freedom assertion, atomic wait, back-off bounded
  by time.
- `references/benchmarking-and-statistics.md`: layout as a hidden variable, percentiles up to
  p99.99 and the maximum, sourced PGO/LTO/BOLT/Propeller rows (shared log, R3.5).
- One-line pointers were added to `.claude/skills/low-latency-hpc-engineering/SKILL.md` (it
  exists) for allocators, lock-free structures, kernel tuning, SIMD and profiling method. No
  pointer was written to a skill that does not exist yet.
- `NOTICE.md` (new) lists the five books consulted as topic checklists and states that no text
  was copied. The books were used only to confirm that the topics above belong in this skill.

### Compile results (round 3)

Compiler Explorer, GCC 16.2 (`g162`), Clang 23.1 (`clang2310`), MSVC 19.51
(`vcpp_v19_51_VS18_6_x64`), warnings as errors.

| Block | Standard | GCC 16.2 | Clang 23.1 | MSVC 19.51 |
|---|---|---|---|---|
| code-style-and-doctrine.md canonical example | C++20 | ok, ran 0 | ok, ran 0 | C4324 at `/W4 /WX`, as the text says |
| concurrency-memory-model.md SPSC queue | C++17 | ok | ok | ok |
| memory-and-ownership.md arena | C++17 | ok | ok | ok |
| performance-engineering.md benchmark | C++17 | unchanged since round 2 | | |

### Status at the end of round 3

Every item that rounds 1 and 2 listed as not confirmed, read through, spot-checked, left as
written or for the maintainer to decide is closed above: verified and kept with its source,
corrected, or removed. `bash eng/check-kit.sh`: OK. `SKILL.md`: 351 lines.

What cannot be done without hardware or a local toolchain, and why:

1. **No figure in the kit was measured by the kit's authors.** Every number is a published one
   with its hardware and year; the commands under each table are the way to obtain the target's
   own numbers. Running them needs a Linux machine with `perf` access.
2. **`scripts/perf-triage.sh` and `scripts/sanitizer-matrix.sh` were not executed** (no Linux
   `perf`, no local compiler here); the CMake configure step of `scripts/new-cpp-project.sh` was
   not run (no CMake here). Their logic was read and their generated C++ compiled, as recorded in
   round 2.
3. **The Google Benchmark block in performance-engineering.md was compiled, not linked or run**
   (Compiler Explorer builds it only for GCC and Clang, and the block needs the library at link
   time).
4. **Cross-NUMA latency, memory bandwidth, fsync time, RDMA and kernel-bypass latency** have no
   figure in the text because none could be tied to a fetched primary source with hardware and
   year; each names the tool that measures it.
5. **The cache-line size of Apple silicon** stays unstated: no Apple developer document giving it
   was found (the XNU header only defines a capability flag for a 128-byte line). The text tells
   the reader to query the machine.

## Final revision (2026-11-30)

Second, independent pass over every file of the skill (`SKILL.md`, 22 references, 3 assets, 3
scripts, `NOTICE.md`), read in full. The nine references shared with `code-reviewer-cpp` and
`low-latency-hpc-engineering` are logged in `shared-cpp-references.md`; their final copies were
copied over the other two skills and checked byte-identical with `cmp`.

### Changes

| File | Was | Now | Source |
|---|---|---|---|
| `references/event-driven-realtime.md` | "By default the kernel reserves 5% of each second for non-real-time tasks (`sched_rt_runtime_us` = 950000 ...), so a spinning real-time thread is throttled" | the defaults throttled real-time tasks up to Linux 6.11; from 6.12 the per-CPU fair server (50 ms in 1000 ms) runs waiting normal tasks, and without `CONFIG_RT_GROUP_SCHED` the value "only serves for admission control of deadline tasks" (wording since 6.14); on an isolated CPU there is nothing to give way to | `Documentation/scheduler/sched-rt-group.rst` at v6.13, v6.14 and v7.3 (diffed); `sched-deadline.rst` 4.1 at v7.3; `kernel/sched/rt.c` at v6.11 (throttling unconditional) and v6.12 (throttling inside `#ifdef CONFIG_RT_GROUP_SCHED`); `kernel/sched/deadline.c` v7.3 (`50 * NSEC_PER_MSEC`, `1000 * NSEC_PER_MSEC`); FACTS.md |
| `references/concurrency-architecture.md` | "libstdc++ needs TBB and `-ltbb`" (re-read from disk first, keeping the other reviewer's `par_unseq` fix) | libstdc++ from GCC 10 uses TBB when `<tbb/tbb.h>` is found and then needs `-ltbb`; without TBB it selects a serial backend and runs `par` on the calling thread; GCC 9.1 does not compile `<execution>` without TBB; check the macro and that the work spreads | `libstdc++-v3/include/bits/c++config` on the gcc-16 branch (`_GLIBCXX_USE_TBB_PAR_BACKEND __has_include(<tbb/tbb.h>)`, else `_PSTL_PAR_BACKEND_SERIAL`); measured on Compiler Explorer: GCC 16.2 and 10.1 print `backend: serial`, one thread used; GCC 9.1 fails in `pstl/parallel_backend.h`. The libstdc++ status page (Note 3) still says `-ltbb` "must be used" - true only when TBB is found |
| `SKILL.md` doctrine 14 | "`perf lock` for lock contention" | `perf trace -s -e futex` and an off-CPU profile for user-space lock waits; `perf lock` sees only the kernel's own locks | perf-lock(1) at v7.3 (its lock types are kernel types); FACTS.md |
| `references/performance-engineering.md` | lock contention: "`perf lock record`" | futex counts and `perf record --off-cpu` for user-space mutexes; `perf lock` reports kernel locks | perf-lock(1); perf-record(1) `--off-cpu` (present from v5.19) |
| `scripts/perf-triage.sh` | fallback advice "perf lock record / perf sched"; event-name parser stripped only a trailing `/` after a PMU prefix | futex tracing and `--off-cpu`, `perf sched` for run-queue delay; the parser also strips a modifier after the last slash (`cpu_core/instructions/u`) | same; parser tested on sample CSV lines (`cycles:u`, `cpu_core/instructions/u`, `cpu_core/branches/`, `<not supported>`) |
| `references/concurrency-memory-model.md` | seqlock orderings with `atomic_thread_fence`, nothing on sanitizers | note: GCC 16.2 rejects the fence under `-fsanitize=thread` (`-Wtsan`, an error with `-Werror`), Clang 23.1 accepts it, and a clean TSan run says nothing about the ordering the fence provides | compiled on Compiler Explorer (GCC: "'atomic_thread_fence' is not supported with '-fsanitize=thread' [-Werror=tsan]"; Clang: clean); FACTS.md; FOLLOWUPS item |
| `references/hardware-substrate.md` | cache table gives Zen 5 L3 as "96 MB per 8 cores" with no caveat | keeps Fog's figures and adds that L3 size depends on the part: AMD lists 32 MB for the 8-core Ryzen 7 9700X and 96 MB for the 8-core Ryzen 7 9800X3D (stacked 3D V-Cache) | Fog, microarchitecture manual 2026-05-23, tables 24.1 and 25.1 (re-read); amd.com product pages for Ryzen 7 9700X, 9800X3D and Ryzen 9 9950X |
| `references/latency-and-queueing.md` | the standard matrix multiply costs O(N² + N³/B) misses (no condition); vEB "vs about log2(N/B) for a sorted array or a pointer-based binary tree (section 4.1)" | the O(N² + N³/B) bound assumes A row-major and B column-major; the comparison is with binary search on a sorted array, cited to theorem 3 (section 3.2.2) | Demaine, "Cache-Oblivious Algorithms and Data Structures" (2002), theorems 3 and 4 and section 4.1, read in the PDF |
| `references/memory-and-ownership.md` | `launder` needed when "either is a base-class subobject" | in C++20 and C++23, a potentially-overlapping subobject (base class or `[[no_unique_address]]` member); pointer to the shared file for the C++26 draft wording | N4950 [basic.life]/8; eel.is/c++draft/basic.life/9 |
| `references/code-style-and-doctrine.md` | locked RMW "8 on Zen 4"; tool table: `hdr_histogram_c`, `librdkafka` under "Concurrency"; test command `ctest --test-dir build` | "8-9 on Zen 4" as in the sourced table; `HdrHistogram_c`; librdkafka moved to an "I/O and messaging" row; `ctest ... --output-on-failure --no-tests=error` | `cpp-hot-path-semantics.md` (uops.info row); `.claude/rules/testing.md`; FACTS.md (CTest) |
| `assets/latency-budget-template.md` | "If ρ > 0.7, the tail is a capacity problem" (a fixed threshold, contradicting "there is no safe constant" in `latency-and-queueing.md`) | gives ρ/(1-ρ) at 0.7, 0.8 and 0.9 and says to compare the wait at the actual ρ with the budget; no universally safe ρ | M/M/1 formulas as in `latency-and-queueing.md` section 4 (internal contradiction resolved in its favour) |
| `scripts/new-cpp-project.sh` | generated sources carried comments that restate the code ("program entry point", "success", "the timed loop", "known input" ...); bench multiplied `int64_t` by `sizeof` (mixed signedness); header said "saturating semantics not applied"; README test line without `--no-tests=error` | what-comments removed, why-comments kept; `static_cast<std::int64_t>(sizeof(...))` and explicit `<cstddef>`/`<cstdint>` includes; "The sum modulo 2^64 (unsigned arithmetic wraps)"; `--no-tests=error` | `.claude/rules/coding-style.md`, BRANIAC.md comment rule; `.claude/rules/testing.md` |

### Scripts

- `scripts/perf-triage.sh`: re-read against perf-stat(1) at v7.3 (CSV fields: value, unit, event,
  run time, percentage, optional variance with `-r`; the script reads only fields 1 and 3), `-p`
  with a `sleep` command, `-r`, `-x,`, `-o`. Changed as above; `bash -n` clean.
- `scripts/sanitizer-matrix.sh`: re-read against the Clang ASan, UBSan, TSan and MSan pages
  (`halt_on_error`, `print_stacktrace`, `second_deadlock_stack`, `-fsanitize-memory-track-origins=2`,
  `-fno-sanitize-recover=all`); `$?` in the `else` branch is the status of the `if` command (bash).
  No change; `bash -n` clean.
- `scripts/new-cpp-project.sh`: run locally into the scratch folder (`demo`); the generated
  `CMakePresets.json` parses as JSON (version 3, six presets). The generated header, library, app,
  test and benchmark were assembled into single translation units and compiled on Compiler Explorer
  with the script's own warning set plus `-Wall -Wextra -Wpedantic -Werror`: app and test built and
  ran on GCC 16.2 and Clang 23.1 (app prints `10`, test exits 0) and on MSVC 19.51 (`/W4 /WX`);
  the benchmark compiled against Compiler Explorer's Google Benchmark (trunk) on GCC and Clang.
  CMake itself was not run (none installed here).

### Re-verified and found correct (in bulk)

- `references/event-driven-realtime.md`: `MAP_POPULATE` best effort, `MADV_POPULATE_WRITE` 5.14,
  `MCL_ONFAULT` 4.4 (man pages); Disruptor wait strategies; PREEMPT_RT mainline in 6.12; the
  `irqbalance --banirq` advice matches irqbalance(1).
- `references/networking-kernel-bypass.md`: `SO_BUSY_POLL` text and `busy_read`/`busy_poll` (socket(7),
  re-fetched: "will increase both CPU utilization and power usage"); delayed-ACK bounds; RoCEv2 port
  4791; `rte_ring` RTS/HTS.
- `references/debugging-sanitizers.md`: Valgrind Quick Start "eg. 20 to 30 times" (re-fetched);
  vptr and TypeSanitizer as in FACTS.md; GCC `-Og` and the `-O1` advice of the sanitizer manuals.
- `references/database-internals.md`: PostgreSQL 19.0 was released 2026-11-19 (postgresql.org
  versioning page), so "PostgreSQL 19 documentation" is current; skip scans in 18.
- `references/performance-engineering.md`: GCC 16.2 rejects `-flto=thin` ("unrecognized argument");
  RDTSC/RDTSCP figures as in the sourced table.
- `references/hardware-substrate.md`: reorder-buffer sizes 224 / 256 / 320 (Fog text); x86-64
  levels; MSVC lacks `std::aligned_alloc`.
- `references/algorithms-for-architects.md`: Bloom arithmetic (9.59 bits/key, k = 6.6 → 7; 1 B keys
  at 1% = 1.2 GB), HyperLogLog 1.5 KB / 2% (Flajolet et al. abstract), Snowflake layout, power of two
  choices bounds.
- `references/latency-and-queueing.md`: M/M/1, M/D/1 (P-K formula), Little's law, E[N] values,
  0.99^100 ≈ 0.37, hedging at p95 limiting extra load to about 5%.
- `references/architecture-patterns.md`, `distributed-systems.md`, `language-mastery.md`,
  `leetcode-session-format.md`: cmake-cxxmodules(7) toolchain minimums, vcpkg has no lockfile,
  symver attribute GCC 10, `saturating_add` naming, erroneous behaviour for automatic variables in
  the C++26 draft (consistent with the updated `coding-style.md`).
- No `assert` with a side effect, no conflict marker, no repeated paragraph in any file (scripted
  scan of all four skills).

### Compiled on 2026-11-30 (Compiler Explorer)

| Block | GCC 16.2 | Clang 23.1 | MSVC 19.51 |
|---|---|---|---|
| `concurrency-memory-model.md` SPSC queue (C++20) | ok | ok | ok |
| `memory-and-ownership.md` arena (C++20) | ok | ok | ok |
| `code-style-and-doctrine.md` canonical example | ran, exit 0 | ran, exit 0 | C4324 at `/W4 /WX`, as the text says |
| `performance-engineering.md` Google Benchmark block (library `benchmark` trunk) | ok | ok | |
| seqlock fence under `-fsanitize=thread` (new note) | rejected (`-Werror=tsan`) | ok | |
| libstdc++ parallel backend probe (new text) | 16.2 and 10.1: serial, 1 thread; 9.1: does not compile | | |
| `__cpp_lib_parallel_algorithm` probe | 201603 | undefined with `-stdlib=libc++` | 201603 |
| `new-cpp-project.sh` output (app, test, bench) | ran / ran / compiled | ran / ran / compiled | app and test ran |

Not settled here: nothing.
