# Review log: low-latency-hpc-engineering

Technical review of `kit/.claude/skills/low-latency-hpc-engineering/` (the files this skill does not
share with other skills). Review dates: 2026-11-25 and 2026-11-26. The nine shared reference files
are covered by `docs/reviews/shared-cpp-references.md` and were not edited here.

Method. Claims were checked against primary sources fetched on the review dates. C++ examples were
compiled through the Compiler Explorer API on GCC 16.2 (`g162`), Clang 23.1 (`clang2310`) and, where
noted, MSVC 19.51 (`vcpp_v19_51_VS18_6_x64`) with `-Wall -Wextra -Wpedantic -Werror` (`/W4 /WX
/permissive-`); programs with a `main` were run on GCC and Clang. Rust examples were compiled on the
Rust Playground (edition 2024). **No Python interpreter is available on this machine** (`python` and
`python3` are the Microsoft Store stubs), so the four Python scripts were read line by line and then
executed remotely on Compiler Explorer's Python runners; `perf_triage.sh` was checked with
`bash -n` and against a stand-in for `perf` (no Linux `perf` here). Details are in the scripts
section.

Standard applied to numbers: a duration or percentage that has no source is either removed or
labelled as an order-of-magnitude illustration; none is presented as a measurement.

Depth of review per file is stated in the last section.

---

## SKILL.md

| # | Was | Now | Source |
|---|---|---|---|
| 1 | Scope table named seven skills that do not exist in this kit (`advanced-rust-engineering`, `interview-mode-cpp`, `python-core-mastery`, `llm-systems-specialist`, `gcp-hpc-gpu`, `google-cloud`, `gcp-devops-finops-secops`) | Table points at the kit's skills by in-repo path: `advanced-cpp-engineering`, `code-reviewer-cpp`, `cpp-standards`, `cpp-build-tooling`, `cpp-testing`, `cpp-stl`, `cpp-modern-idioms`, `cpp-coding-standards`, `principal-dsa-cpp`; one sentence says what is outside the kit | directory listing of `kit/.claude/skills/` |
| 2 | Nothing said who runs commands that change machine state | New short section "Machine-wide state belongs to the user": kernel parameters, sysctl, `/proc` and `/sys` writes, governors, IRQ affinity, hugepages, services are explained and printed, the user decides and runs them; no `sudo`, no installs; scripts follow the same rule (correctness gap against the kit's safety rules) | `kit/.claude/braniac/BRANIAC.md`, `kit/.claude/rules/00-braniac.md` |
| 3 | "Numbers that anchor every estimate" gave figures such as "L1d hit ~1 ns (4-5 cyc)", "Uncontended atomic RMW ~15-25 ns", "`rdtsc` ~10-15 ns", "STREAM-achievable fraction 75-90%; anything below 60% is a config bug", presented as 2026 server facts | Table kept, relabelled "order-of-magnitude illustrations, not measurements and not vendor figures", values coarsened to orders of magnitude, pointer to vendor optimization manuals and uops.info for exact latencies. The STREAM percentages were removed (no source). The atomic RMW row no longer contradicts its own note | no primary source exists for the original values as stated; standard applied as in the shared files |
| 4 | "Per-socket DRAM (12ch DDR5-6400) ~500-600 GB/s", "(16ch, MRDIMM) ~1.6 TB/s Zen 6 'Venice' / Diamond Rapids class" | The arithmetic is shown (channels x MT/s x 8 B: 614 GB/s and 1.6 TB/s theoretical) and the second row is marked as a vendor-announced configuration to check per SKU | arithmetic; AMD and Intel announcements as reported by trade press (not a primary source, hence "check the SKU") |
| 5 | "AVX10.2 (Diamond Rapids and Nova Lake ...; the proposed 256-bit-only cap was withdrawn, so 512-bit is available across implementations)" | "Intel's current specification requires 512-bit support, the earlier 256-bit-only option was dropped"; product names removed from this line | Intel AVX10 architecture specification as reported by https://phoronix.com/news/Nova-Lake-Does-AVX10.2-APX ; product-level 512-bit claims are trade-press only: **unconfirmed**, removed |
| 6 | "June 2026 TOP500: five systems exceed one exaflop ... LineShine (China, 2.198 EF, CPU-only, 13.8M cores) ... Aggregate list performance 18.74 EF"; closing remark about a 1000-GPU cluster | November 2026 list (same top five); "at or above one exaflop" (JUPITER Booster is listed at exactly 1,000.00 PFlop/s); "CPU-only" and the aggregate figure removed (not on the list page); the remark removed | https://top500.org/lists/top500/2026/11/ , https://top500.org/lists/top500/2026/06/ |
| 7 | Dual-language table: "LTO (`-flto=thin`)" for C++ | "`-flto` on GCC, `-flto=thin` or `-flto=full` on Clang" (`-flto=thin` is a Clang option) | tested on Compiler Explorer: GCC 16.2 rejects `-flto=thin` ("unrecognized argument to `-flto=` option: `thin`") and accepts `-flto`; Clang 23.1 accepts `-flto=thin` |
| 8 | "Portable SIMD: C++26 `std::simd`" | "`std::simd` is a C++26 draft feature with partial libstdc++ 16 support only" | `kit/.claude/skills/cpp-standards/references/cpp26.md`; compiled test on GCC 16.2 (see simd section) |
| 9 | "Atomics ... (same C11 model)"; "loom (exhaustive, C11 model)" | "the C++20 rules, without `consume`"; "loom (model checker; does not cover every C11 execution)" | https://doc.rust-lang.org/std/sync/atomic/index.html ; https://github.com/tokio-rs/loom (README) |
| 10 | "`std::execution` (C++26 senders)" listed as available data parallelism | "C++17 parallel algorithms; `std::execution` senders are a C++26 draft feature no standard library ships yet" | `cpp26.md` in `cpp-standards` |
| 11 | "exceptions: zero-cost until thrown, then µs" | "no cost on the non-throwing path with table-based unwinding, expensive when thrown (measure)" | unsourced figure removed |
| 12 | "FFI boundary ... no unwinding across the boundary" | "unwinding may cross only an `extern \"C-unwind\"` boundary" | https://doc.rust-lang.org/nomicon/ffi.html#ffi-and-unwinding |
| 13 | "No-alias promise ... `&mut T` (checked, free) - a genuine Rust advantage" | "`&mut T` (checked by the compiler)" | marketing wording removed |
| 14 | Scripts: "All are stdlib-only Python 3 or POSIX shell"; `perf_triage.sh` "collects the TMA-relevant counters ... bottleneck verdict"; `latency_stats.py` "HDR-style histogram ... effect size"; `struct_layout.py` "optimal reordering" | `perf_triage.sh` needs bash, awk and Linux `perf` (it uses bash arrays, so it is not POSIX sh) and collects portable counters with a heuristic verdict; `latency_stats.py` has a log-scale histogram (12 buckets, not an HdrHistogram) and reports Mann-Whitney U plus the bootstrap interval of the median difference; `struct_layout.py` assumes the common 64-bit ABIs and is a planning aid | the scripts themselves |
| 15 | "Turbo-shaped results ... production runs at base clock under sustained AVX-512 load" | "production under sustained load may run at a lower one" | frequency behaviour is part-specific; no source for the general statement |
| 16 | Non-negotiable 7 (control the environment) | One sentence added: the user makes these machine-level changes | kit safety rules |
| 17 | Description: "C++26 std::simd" | "C++26-draft std::simd" | `cpp26.md` |

Checked and found correct: YAML header (`name: low-latency-hpc-engineering`, `description`); every
`references/`, `scripts/` and `assets/` path named in the file exists; Contract B's Amdahl example
(3.5x on 40% of runtime gives 1/(0.6 + 0.4/3.5) = 1.40x); the TMA level-1 categories; the anti-pattern
list; `benchmark::DoNotOptimize` and `std::hint::black_box` (stable, https://doc.rust-lang.org/std/hint/index.html).

Left as is, for the maintainer: the header line `license: Proprietary` (no other kit skill written for
this kit has one); the opening "Operate as a Principal Performance Engineer" paragraph (teaching
approach, makes no checkable claim about a named company).

## references/lock-free-and-memory-model.md

| # | Was | Now | Source |
|---|---|---|---|
| 1 | "C++ and Rust share the same memory model (C11/C++11 atomics)" | Rust atomics follow the C++20 rules without `consume`; compile status of the examples stated | https://doc.rust-lang.org/std/sync/atomic/index.html |
| 2 | "consume: deprecated in practice; every implementation promotes it to acquire" | Discouraged since C++17, deprecated in the C++26 draft with the meaning of acquire; Rust has none | https://en.cppreference.com/w/cpp/atomic/memory_order |
| 3 | acquire/release described only as reordering barriers; "~95% of correct lock-free code uses exactly this" | The reordering picture is marked informal and the standard's rule is given (the release store synchronizes with an acquire load *that reads its value*); the percentage is removed | cppreference `memory_order`, "Release-Acquire ordering" |
| 4 | "relaxed ... reference count increments (decrements need release/acquire - see below)" (nothing below) | States what is needed: release on the decrement, an acquire operation before destruction | standard reasoning; same rule as libstdc++/Boost `shared_ptr` documentation (not re-fetched: stated as reasoning) |
| 5 | seq_cst "Costs a store-buffer drain on x86 and a full barrier on Arm/POWER"; cost table "acquire load: barrier on Arm", "release store: barrier on Arm" | x86-64: seq_cst store is `xchg`, loads and release stores are `mov`; AArch64: `stlr` for release and seq_cst stores, `ldar` for acquire and seq_cst loads (dedicated instructions, no separate barrier) | generated code inspected on Compiler Explorer, GCC 16.2 x86-64 and ARM64 GCC 16.2, `-O2` |
| 6 | Cost table with "~1 ns", "~20-50 cyc", "~15-25 ns", "50-200 ns", "200 ns - several µs" in three columns | Two columns, instructions named, magnitudes only, labelled as illustrations | unsourced figures |
| 7 | "x86-TSO gives acquire/release semantics ... for free, so under-synchronized code passes every test on x86 and breaks on Arm (Graviton, Grace, Apple)" | Kept, plus the missing half: too-weak orderings are still wrong on x86 because the compiler follows the language rules; product names dropped | cppreference `memory_order` ("No additional CPU instructions are issued" on strongly ordered systems) |
| 8 | C++ CAS fragment (no declarations; did not compile alone) | Complete translation unit (`Node`, `head`, `push`), marked push-only | compiled: GCC 16.2, Clang 23.1, MSVC 19.51; run on GCC and Clang |
| 9 | Rust CAS fragment: a bare expression with undefined names | Complete `unsafe fn push` with a `# Safety` section, SAFETY and ORDERING comments, retry loop that uses the value returned on failure | Rust Playground stable: builds and runs, Clippy clean, Miri clean |
| 10 | SPSC ring: no includes, unqualified `size_t`, `static_assert((N & (N-1)) == 0)` accepts N = 0 | Includes added, `std::size_t`, `N != 0` checked, "producer/consumer thread only" comments, a paragraph with the conditions of use and what was run | compiled on the three compilers (MSVC needs `/wd4324`: its `/W4` warns that the structure was padded, which is the intent); run with two threads on GCC and Clang; run under `-fsanitize=thread` on Clang 23.1 with no report |
| 11 | "Cached opposite index ... frequently a 2-3x throughput difference" | Number removed; "measure" | unsourced |
| 12 | "Padding to the destructive interference size" with a literal 64 and no explanation | Explains why the literal: the constant is implementation-defined and differs (GCC 16.2: 64 on x86-64, 256 on AArch64) | https://en.cppreference.com/w/cpp/thread/hardware_destructive_interference_size ; values printed on Compiler Explorer (GCC 16.2 x86-64: 64/64; Clang 23.1 + libc++: 64/64; ARM64 GCC 16.2: 256 destructive, 64 constructive, read from the generated code) |
| 13 | "Vyukov bounded MPMC ... Implemented by `moodycamel::ConcurrentQueue` (unbounded variant), `crossbeam::queue::ArrayQueue`, `folly::MPMCQueue`" | Only `ArrayQueue` is attributed to Vyukov's design (its source says so); the other two are named as other MPMC queues with their own designs | https://github.com/crossbeam-rs/crossbeam/blob/master/crossbeam-queue/src/array_queue.rs ("The implementation is based on Dmitry Vyukov's bounded MPMC queue") |
| 14 | "a producer claims slot `pos` by CAS on the position counter and then waits until `seq == pos`; the consumer sets `seq = pos + capacity`" | Correct order: the sequence is compared first, the CAS happens only when `seq == pos`, the producer then stores `pos + 1`, the consumer stores `pos + capacity` | same source file (`push`: stamp loaded and compared before `compare_exchange_weak`; `slot.stamp.store(tail + 1)`; `pop`: `head.wrapping_add(self.one_lap)`). Vyukov's own page (1024cores.net) now redirects to an unrelated domain and was not used |
| 15 | "C++26 `std::hazard_pointer`" listed as an available implementation; `folly::rcu` listed under EBR | `<hazard_pointer>` and `<rcu>` marked as C++26 draft, shipped by no standard library as of 2026-11; Folly's RCU moved to the RCU row | `cpp26.md` in `cpp-standards` (libstdc++, libc++, MSVC STL: no) |
| 16 | "`std::shared_ptr` atomics are slower than most alternatives; `atomic<shared_ptr>` is correct but not fast" | "C++20 `std::atomic<std::shared_ptr<T>>` is correct, but an implementation may use an internal lock: check `is_lock_free()` and measure" | https://en.cppreference.com/w/cpp/memory/shared_ptr/atomic2 (C++20; `is_always_lock_free` is implementation-defined); performance claim removed |
| 17 | "The ABA problem is the reclamation problem wearing a different hat" | Reworded: tied to reclamation, with the mechanism (address reuse) stated | wording precision |
| 18 | **Seqlock example copied a plain `Payload` while a writer may be storing: a data race (undefined behaviour) in the published code**, with a caveat saying so; writer re-read `seq` twice | Example rewritten with the payload as `std::atomic<std::uint64_t>` words accessed with `relaxed`, the fences kept, and a paragraph that derives the correctness from [atomics.fences]; the caveat now says the plain-payload shortcut is UB and names what the Rust `seqlock` crate actually does | https://eel.is/c++draft/atomics.fences (release fence synchronizes with acquire fence); https://github.com/Amanieu/seqlock/blob/master/src/lib.rs (`read_volatile` into `MaybeUninit<T>`, `fence(Release)` in `begin_write`, `fence(Acquire)` in `read`); compiled on the three compilers, run with a writer and a reader on GCC and Clang (no torn read observed), run under TSan on Clang 23.1 with no report |
| 19 | "Rust's `seqlock` crate and Linux's `seqlock_t` both document this tension" | Only the crate is cited, for what its source shows | the claim about `seqlock_t` documentation was not verified: removed |
| 20 | "`_mm_pause` / ... `YIELD` on Arm"; "(~1-5 µs)" | Header named; "a few µs" | https://doc.rust-lang.org/core/arch/x86_64/fn._mm_pause.html (no target feature required on x86-64) |
| 21 | TSan row "Understands C++/Rust atomics"; code comment "~5-15x slowdown" | Clang's documented figures (5x-15x time, 5x-10x memory), Rust needs nightly, not on MSVC | https://clang.llvm.org/docs/ThreadSanitizer.html |
| 22 | loom: "Exhaustive model checker over the C11 memory model ... explores all interleavings. The single most valuable tool in this list" | What the README says, including its two stated limits (not every C11 execution; `SeqCst` treated as `AcqRel`); superlative removed | https://github.com/tokio-rs/loom (README) |
| 23 | "CDSChecker ... loom is a descendant of CDSChecker's technique"; Relacy "header-only exhaustive verifier" | "loom's state-reduction techniques come from the CDSChecker paper"; Relacy described without "header-only" and "exhaustive" | loom README; Relacy properties not re-verified, so only the uncontested description is kept |
| 24 | loom Rust example: a test with an empty body and one-line `#[cfg]` imports | A complete example (function under test plus a loom test module), with a note on how to declare `cfg(loom)` and what could not be compiled here | Playground stable: the non-loom half compiles; without the `check-cfg` entry rustc warns "unexpected `cfg` condition name: `loom`" (observed). **The loom test module itself was not compiled** (no `loom` crate on the Playground) |
| 25 | Decision tree: "(< ~100 ns)", "Uncontended lock/unlock is ~15-25 ns"; "blocks every waiter for a scheduling quantum - milliseconds" | Figures removed or softened to "can be milliseconds" | unsourced |

Checked and found correct: the preference order no sharing > single-writer > mutex > lock-free >
wait-free (opinion, clearly marked as such); the SPSC orderings (relaxed on the owner's index,
acquire on the other side's index, release on publication); definitions of wait-free, lock-free and
obstruction-free; Michael-Scott queue and Chase-Lev deque descriptions; test-and-test-and-set advice;
the review checklist.

Not verified against a source (kept, uncontested general knowledge): that `folly::MPMCQueue`,
`moodycamel::ConcurrentQueue`, the `rtrb`, `ringbuf` and `haphazard` crates, `liburcu`, herd7 and
cppmem exist and do what the one-line descriptions say.

## references/simd-and-vectorization.md

| # | Was | Now | Source |
|---|---|---|---|
| 1 | "**C++26 `std::simd`** (P1928) shipped with the standard in March 2026" | "`std::simd` (C++26 draft, P1928)"; a status paragraph at the top says which compilers have it | `kit/.claude/skills/cpp-standards/references/cpp26.md` (C++26 is a draft; first DIS ballot not approved); Compiler Explorer: `#include <simd>` works on GCC 16.2, `__cpp_lib_simd` is undefined there, Clang 23.1 with libc++ and MSVC 19.51 report the header missing |
| 2 | **Both C++ `std::simd` examples used the Parallelism TS v2 API under the C++26 names** (`std::native_simd<float>`, `V x(ptr, std::element_aligned)`, `x.copy_to(...)`, `std::reduce(acc)`, `namespace stdx = std`): they do not compile against C++26 `<simd>` | Rewritten with the C++26 draft API: `std::simd::vec<float>`, `std::simd::unchecked_load<V>(span)`, `std::simd::unchecked_store`, `std::simd::reduce`; the text now says the TS API is a different one | https://en.cppreference.com/w/cpp/numeric/simd ; compiled and run on GCC 16.2 `-std=c++26` (also with `-march=x86-64-v3`) with a test `main` (scale then dot of 37 elements, exact result) |
| 3 | "standard-library support is still landing across toolchains in 2026" | Exact state: only libstdc++ 16, partial; lane count is fixed by compile flags (4 by default on x86-64, 8 with `-march=x86-64-v3`, measured) | Compiler Explorer runs |
| 4 | "AVX2 + FMA ... every server x86 since ~2015 ... the safe portable target" | "the `x86-64-v3` level"; states that FMA is a separate feature and which flag the FMA intrinsic needs | compiled: `_mm256_fmadd_ps` fails with `-mavx2` alone on GCC 16.2 and Clang 23.1 ("requires target feature 'fma'"), compiles with `-mavx2 -mfma` and with `-march=x86-64-v3`; https://doc.rust-lang.org/core/arch/x86_64/fn._mm256_fmadd_ps.html (target feature `fma`) |
| 5 | AVX-512 row: "AMD Zen 4 (double-pumped) and Zen 5 (full 512-bit datapath) ... historic downclocking concerns are much reduced on current parts" | Vendor-neutral: where it exists, that it is a family of subsets, and "measure the achieved frequency" | the per-part datapath and frequency claims have no primary source here: removed |
| 6 | AVX10.2 / APX rows named "Diamond Rapids (2027)" and "Nova Lake client" and said 512-bit "is available across implementations" | "announced by Intel for future Xeon and Core parts"; specification statement kept, product statement replaced by "check the shipping part" | product support is documented by Intel's reference manual as reported by https://phoronix.com/news/Nova-Lake-Does-AVX10.2-APX ; whether every part executes 512-bit is **unconfirmed** |
| 7 | "length-agnostic code (SVE/RVV style, which `std::simd`/`core::simd`/Highway all accommodate)" | Corrected: `std::simd::vec<T>` and `core::simd` types have a compile-time width; Highway is the one with SVE/RVV targets | https://github.com/google/highway (README target list: SVE, SVE2, RVV); `Simd<T, N>` in Rust and `vec<T, N>` in C++26 carry the lane count as a constant |
| 8 | Highway: "the pragmatic production choice today ... covers SSE4 through AVX-512, NEON, SVE, RVV and WASM, and - decisively - ships" | Target list from the README (SSE2 to AVX-512 and AVX10.2, NEON, SVE, SVE2, RVV 1.0, POWER, IBM Z, LoongArch, WebAssembly); marketing words removed; the closing comment names `foreach_target.h`, `HWY_EXPORT` and `HWY_DYNAMIC_DISPATCH` as the README describes them | https://github.com/google/highway (README); example compiled and run against Highway trunk on GCC 16.2 and Clang 23.1 (MSVC on Compiler Explorer has no Highway headers: not compiled there) |
| 9 | ISPC "typically beats hand-written intrinsics for image, physics, and ray kernels" | Claim removed | no source |
| 10 | Rust `core::simd` example imported `StdFloat` and `num::SimdFloat` without using them; "remains nightly-only as of 2026. It is the best ergonomics available and the eventual destination" | Imports reduced to `f32x8`; "nightly-only as of Rust 1.100 (2026-11)" | Playground: builds, runs and is Clippy-clean on nightly; on stable it fails with E0554 (`#![feature]` may not be used on the stable release channel) |
| 11 | Rust `std::arch` example: `unsafe fn` with `#[target_feature(enable = "avx2,fma")]` that used only AVX intrinsics, raw-pointer intrinsics called without an `unsafe` block, detection of `avx2` and `fma` | Safe `#[target_feature(enable = "avx")]` function, `as_chunks_mut::<8>()`, an `unsafe` block with a SAFETY comment around the pointer intrinsics, detection of `avx`; the text explains which feature each intrinsic needs | https://doc.rust-lang.org/core/arch/x86_64/fn._mm256_loadu_ps.html (target feature `avx`, `unsafe fn`, no alignment requirement); Playground stable: builds, runs, Clippy-clean |
| 12 | Rust dot product: 4 scalar accumulators with index arithmetic | 8 accumulators over `as_chunks::<8>()`, no index arithmetic; version requirements stated | Playground stable with `multiversion` 0.8.1: builds, runs (exact result on a 37-element test), Clippy-clean; attribute syntax per https://docs.rs/multiversion/latest/multiversion/attr.multiversion.html |
| 13 | pulp: "Write the kernel once as a generic over an `Arch`" | Generic over the `Simd` trait, run through `Arch::new().dispatch(...)` | https://docs.rs/pulp/latest/pulp/ |
| 14 | "`std::simd`'s `as_simd`" | "Rust's slice `as_simd`"; an explicit list of alignment requirements added (`load` 16/32/64 bytes, `loadu` none, streaming stores aligned plus `_mm_sfence`) | https://doc.rust-lang.org/core/arch/x86_64/fn._mm512_stream_ps.html (64-byte alignment, `_mm_sfence` requirement); `_mm512_stream_ps` + `_mm_sfence` compiled with `-mavx512f` on GCC 16.2. The 16- and 32-byte figures for `_mm_load_ps` and `_mm256_load_ps` are the vector sizes; their pages were not fetched individually |
| 15 | "typically 4 accumulators for a 4-cycle FMA" (contradicted `computer-architecture.md`, which says 8) | "latency times units: a 4-cycle FMA on two FMA units wants 8 chains" | arithmetic |
| 16 | "lane-crossing permutes are single-port, higher latency"; gather "often no faster than a scalar loop and sometimes slower"; "expect 2-8x on the kernel" | "on many x86 cores (check the instruction on uops.info)"; "do not assume it beats a scalar loop"; "gains at most the lane count" | unsourced specifics removed |
| 17 | "`sleef` crate"; "`sde -skl`" | Removed the crate; "an emulator such as Intel SDE" | not verified |
| 18 | "-ffast-math ... flushes denormals" | Removed from the list of effects | toolchain- and link-dependent; not verified here |
| 19 | "Rust has no stable `fast-math` ... which is a correctness advantage" | "Rust has no `fast-math` compiler flag ... so the reassociation is always visible in the source" | wording |
| 20 | Quoted two diagnostics as if they were the report's fixed text | Describes what the reports name, without quoting text that changes between versions | the quoted strings were not reproduced |
| 21 | "at N large enough to exceed L2 ... SIMD buys almost nothing" | "once the arrays no longer fit in cache ... SIMD buys little ... Confirm with a measurement" | performance claim without measurement softened |
| 22 | "an 8x speedup on 25% of runtime is 1.27x overall" | 1.28x | 1 / (0.75 + 0.25/8) = 1.280 |

Checked and found correct: `__attribute__((target_clones(...)))` and the three dispatch strategies;
the levels `x86-64-v2/v3/v4` as `-march` values (GCC 16.2 and Clang 23.1 accept
`-march=x86-64-v3`); the three tail strategies; `is_x86_feature_detected!`; `as_chunks` stable since
Rust 1.88 (https://doc.rust-lang.org/std/primitive.slice.html); a `#[target_feature]` function may
be a safe `fn` on stable Rust 1.100 (compiled).

Not verified (kept): `-C remark=loop-vectorize` for rustc, GCC `-fopt-info-vec-*` and Clang
`-Rpass*` spellings, `cargo asm` (cargo-show-asm), and the one-line descriptions of xsimd, Eve, Vc,
`wide` and `fearless_simd`.

Compile summary for this file: 3 C++ blocks (2 on GCC 16.2 as C++26; 1 on GCC 16.2 and Clang 23.1 as
C++17 with Highway trunk) and 3 Rust blocks (1 nightly, 2 stable), all exactly as published, no
warnings.

## scripts/

How these were checked. The local `python` is a Microsoft Store stub, so nothing was run on this
machine. The four Python scripts were instead executed on Compiler Explorer's Python runners
(Python 3.12 for the tests below, Python 3.8 as a smoke test of the oldest syntax level they use):
each script's text was sent with a test harness in place of its `if __name__ == "__main__":` tail,
or with command-line arguments. `perf_triage.sh` was checked with `bash -n` and by running it here
under Git Bash against a test double of `perf` that prints canned `perf stat -x,` CSV; it has **not**
been run against a real Linux `perf`.

Safety rules, all five scripts: none calls `sudo`, installs anything, or writes a kernel or system
setting. The Python scripts open only the input files named on the command line, for reading.
`perf_triage.sh` was the one violation: see rows 1 and 2 below.

### scripts/perf_triage.sh

| # | Was | Now | Source |
|---|---|---|---|
| 1 | `OUT="$(mktemp -t perf_triage.XXXXXX)"`: a temporary file in the system temp directory, outside the working directory | `mktemp ./perf_triage.XXXXXX` in the current directory, created only after argument checks, removed by the `EXIT` trap (verified: directory empty after each run) | kit rule: no writes outside the working directory |
| 2 | Printed "For a full run: sudo sysctl -w kernel.perf_event_paranoid=1" and "Install linux-tools ... apt install ... / dnf install perf" | Says what the paranoid level restricts, that changing it is a machine-wide decision for the administrator and that the script does not do it; says which package provides `perf` and that the script installs nothing. No `sudo` command is printed | `kit/.claude/braniac/BRANIAC.md` (nothing installed outside the repo, no `sudo`) |
| 3 | `-d SECONDS` without `-p` or `-C` silently measured `sleep SECONDS`; `-p` or `-d` as the last argument aborted with bash's "unbound variable" | Both are explicit errors with exit status 2 | robustness; exercised with the test double |
| 4 | The awk program keyed counters on the raw event name, so when perf restricts events (`cycles:u` under `perf_event_paranoid=2`) or on hybrid CPUs (`cpu_core/cycles/`, `cpu_atom/cycles/`) no derived metric was printed | Event names are normalised (PMU prefix and modifier stripped), hybrid lines are summed, and a line says when events were restricted; "achieved frequency" is not printed for restricted events (user-only cycles divided by total task time is not a frequency) | https://man7.org/linux/man-pages/man1/perf-stat.1.html (CSV field order: value, unit, event name, run time, percentage, ...); the `:u` and `cpu_core/.../` spellings are from perf's behaviour as I know it and were exercised only with canned input: **not confirmed on a real machine** |
| 5 | With `-C CPUS` perf reports `cpu-clock`, not `task-clock`, so no frequency was derived | `cpu-clock` is used when `task-clock` is absent | same caveat as row 4 |
| 6 | "Look at LLC MPKI and dTLB MPKI below" (they are printed above) | "above" | reading |
| 7 | Header did not say what the script needs or touches | Header states: Linux only, needs bash, awk and perf, installs nothing, changes nothing, where its temporary file goes, and that `-p`/`-C` observe other processes | kit safety rules |

Checked and found correct: the generic event names (`cycles`, `instructions`, `branches`,
`branch-misses`, `cache-references`, `cache-misses`, `stalled-cycles-frontend`,
`stalled-cycles-backend`, `page-faults`, `context-switches`, `cpu-migrations`, `L1-dcache-loads`,
`L1-dcache-load-misses`, `LLC-loads`, `LLC-load-misses`, `dTLB-loads`, `dTLB-load-misses`,
`iTLB-load-misses`) are perf's standard hardware, software and cache event names; the formulas
(IPC = instructions/cycles, MPKI = 1000 x misses/instructions, miss rate = misses/branches,
frequency = cycles / (task-clock in ms x 1e6) in GHz) - the canned input gave IPC 0.500, branch miss
rate 5.000%, LLC MPKI 12.00, 2.999 GHz, as computed by hand. The thresholds in the verdict (IPC < 0.8,
LLC MPKI > 10, dTLB MPKI > 1, branch miss > 3%, frontend > 25%) are the author's heuristics; the
script labels the verdict "heuristic" and they were left as they are.

### scripts/latency_stats.py

| # | Was | Now | Source |
|---|---|---|---|
| 1 | Coordinated-omission correction added `t - k*interval` for every value `> 0`, one synthetic sample more per stalled request than the reference algorithm | Loop condition is `extra >= interval`, the rule of HdrHistogram's `recordValueWithExpectedInterval`; docstrings name it | https://github.com/HdrHistogram/HdrHistogram/blob/master/src/main/java/org/HdrHistogram/AbstractHistogram.java (`recordSingleValueWithExpectedInterval`: `for (missingValue = value - interval; missingValue >= interval; missingValue -= interval)`); test: value 1000, interval 300 gives 1000, 700, 400 |
| 2 | `bootstrap_ci` docstring: "Assumption-free, which is what latency data requires" | States what it does assume (independent, identically distributed samples) and when the interval is not meaningful; the module docstring gained a "Limits" paragraph (autocorrelated samples and CO-corrected samples make the intervals and p-values too optimistic) | standard property of the bootstrap; flagged by `docs/reviews/shared-cpp-references.md` |
| 3 | A line such as `,5` raised `IndexError` (first CSV field empty); `nan` and `inf` were accepted as samples | Malformed and non-finite lines are skipped with a warning | reading; exercised |
| 4 | A 95% interval for p99 was printed from 20 samples upward (with 20 samples p99 is the maximum) | Printed only with at least 1000 samples | reasoning: fewer than about 10 observations lie beyond p99 below that |
| 5 | CV^2 printed as "(high: ...)" when the mean was zero or negative (NaN compared false); an empty line printed when p50 was 0; labels "(low: queueing well behaved)" / "(high: service-time spread dominates the tail)" | Explicit "n/a"; no empty line; labels say what the number means relative to 1 (an exponential distribution has CV^2 = 1) | Pollaczek-Khinchine factor (1 + CV^2)/2 |
| 6 | `--bootstrap` help did not mention cost | Help says the cost grows as iterations x N log N | reading |
| 7 | "reports the effect size" | "reports the size of the difference" (it prints the median difference with its interval and the percentage deltas, not a standardised effect size) | reading |

Checked and found correct (and exercised): nearest-rank percentile, `ceil(p/100 x n)` (p50 of 1..100
is 50, p99 is 99, p99.9 is 100); sample standard deviation with n-1; Mann-Whitney U with average
ranks, tie-corrected variance `n1 n2 / 12 x ((n + 1) - sum(t^3 - t) / (n (n - 1)))` and a two-sided
normal p-value (U = 0 for disjoint samples, U = n1 n2 / 2 and p = 1 for identical samples, U = 2 for
[1,1,2] against [1,3,3]); percentile bootstrap with a fixed seed; the log-scale histogram. End-to-end
runs: single file, `--correct-co --interval 100`, `--compare`, and a file of malformed lines. The
option is `--interval` (not `--interval-us`), as the shared-files log notes.

Left as is: no continuity correction in the normal approximation (immaterial at the sample sizes the
script is meant for); the histogram of a tiny sample that contains non-positive values is unreadable
(the script already warns that such samples are invalid).

### scripts/roofline.py

| # | Was | Now | Source |
|---|---|---|---|
| 1 | Non-temporal stores "(removes ~1/3 of traffic on a pure-write kernel)" | "a fill then moves 1 line per line written instead of 2, a copy 2 instead of 3" (1/3 is the saving for a copy; for a pure write it is 1/2) | arithmetic on read-for-ownership traffic |
| 2 | A negative or zero value for a peak, a count or `--seconds` reached `math.log10` and raised `ValueError` | Every numeric input is validated: positive and finite, exit status 1 with a message | reading; exercised (`--bytes-per-element -8`) |
| 3 | `MACHINES` presets described as "publicly documented order-of-magnitude ceilings" | Described as illustrative round numbers that were not checked against data sheets, with the formulas they come from; the output line says "illustrative, not a vendor figure: measure" | the eight preset pairs were **not verified**; values unchanged |

Checked and found correct: arithmetic intensity = FLOPs / bytes; ridge point = peak GFLOP/s / peak
GB/s; attainable = min(peak, bandwidth x AI); memory-bound when AI is below the ridge; lower bounds
on time. Exercised: 2 FLOPs and 8 bytes per element at 3500 GFLOP/s and 600 GB/s gives AI 0.25, ridge
5.833, attainable 150 GFLOP/s; 1e9 elements in 0.02 s gives 100 GFLOP/s and 400 GB/s, as by hand.

### scripts/scaling_analysis.py

| # | Was | Now | Source |
|---|---|---|---|
| 1 | **The Amdahl and Gustafson fits assumed the smallest measured N is 1**: speedups were taken relative to the first point, but compared with the absolute formulas S(N). With data starting at N = 4 the fitted serial fraction was wrong | One fitting routine for both models compares `model(s, N) / model(s, N_min)` with the measured relative speedup; the Amdahl prediction at `--target` uses the same normalisation; the table says when speedups are relative to an N other than 1 | derivation; test: exact Amdahl data with s = 0.05 is recovered to 1e-6 both with and without the N = 1 point, and exact Gustafson data likewise |
| 2 | Gustafson was fitted by unconstrained linear regression and then only the intercept was used as s (the slope was ignored, so the fit did not minimise the reported error) | One-parameter least-squares fit of s | same test |
| 3 | Fewer than two distinct N above 1 (for example three measurements at the same N) produced NaN parameters, a misleading "near-linear scaling" message and a crash in the plot | At least 3 distinct N are required, and a USL fit that yields NaN is reported as an error | exercised: `1,100 1,101 1,99` exits 1 |
| 4 | N < 1 was accepted (the plot divides by `2 N_max - 1`) | N must be at least 1 and both values finite | reading |
| 5 | USL docstring did not state the approximation made when there is no N = 1 point | States it (lambda is taken as X(N_min)/N_min) and that the linearisation weighs small-N noise more | reading |
| 6 | Comment "golden-section-ish bisection" on a ternary search; two dead assignments | Described as a ternary search; dead code removed | reading |

Checked and found correct: Amdahl S(N) = 1 / (s + (1-s)/N) with limit 1/s; Gustafson
S(N) = s + (1-s)N; USL X(N) = lambda N / (1 + sigma (N-1) + kappa N (N-1)) and its linearisation
(N/C - 1)/(N - 1) = sigma + kappa N; peak N* = sqrt((1 - sigma)/kappa). Exercised: exact USL data
with lambda 1000, sigma 0.03, kappa 0.0005 is recovered to 1e-9 and N* = 44.05.

### scripts/struct_layout.py

| # | Was | Now | Source |
|---|---|---|---|
| 1 | The false-sharing check compared only the cache line of each field's first byte, so a field that spans two lines was not seen on the second | Compares the full range of lines each field touches; names in `--shared` that are not fields are reported; adds the note that an object whose size is not a multiple of the line shares its first and last line with its neighbours in an array | reading; exercised with a 16-byte line |
| 2 | `name:size:align` with alignment 0 raised `ZeroDivisionError`; non-integers raised `ValueError` | Validated: integer, size >= 0, alignment a power of two, size a multiple of the alignment | reading; exercised |
| 3 | "Rust reorders by default ... so the --reorder output is what rustc will do anyway" | The default Rust representation leaves field order unspecified; the output is a minimal-padding order, not a promise about rustc | https://doc.rust-lang.org/reference/type-layout.html (the `Rust` representation: no guarantees of field order) - page not re-fetched in this review; the statement is weakened, not strengthened |
| 4 | Type table said only "typical 64-bit targets"; `string: 32` without saying whose | Comments state the differences that matter: `long` on 64-bit Windows, `std::string` 32 bytes in libstdc++ 16 and MSVC 19.51 but 24 in libc++ 23 and Rust, alignment 16 of 128-bit integers | measured on Compiler Explorer (GCC 16.2: string 32, vector 24, string_view 16, `__int128` 16/16; Clang 23.1 with libc++: string 24; MSVC 19.51: `static_assert(sizeof(std::string) == 32 && sizeof(std::vector<int>) == 24)` holds) and on the Rust Playground (String 24, Vec 24, &str 16, i128 size 16 align 16) |
| 5 | `--line` help: "128 on Apple silicon and where adjacent-line prefetch pairs lines" | "64 on x86-64 and most AArch64 servers; some cores use 128; check `getconf LEVEL1_DCACHE_LINESIZE` or `lscpu`" | vendor-specific claims not verified |
| 6 | Docstring did not say what the model covers | States the rule modelled and what is not modelled (bit-fields, `#pragma pack`, `[[no_unique_address]]`, base classes, vtable pointers) | reading |

Checked and found correct (and exercised): each field at the next multiple of its alignment, tail
padding to the largest alignment (`bool, f64, u32` gives 24 bytes with 7 + 4 bytes of padding; the
same fields sorted give 16 bytes, matching the `static_assert` compiled in `memory-and-cache.md`);
sorting by descending alignment removes all internal padding when every size is a multiple of its
alignment.

## references/dual-language-idioms.md

| # | Was | Now | Source |
|---|---|---|---|
| 1 | Build line `g++ ... -flto=thin ...`; "add ... -static-libstdc++ (deployment sanity)" | `clang++` with `-flto=thin`, and a comment giving the GCC form (`-flto`); the `-static-libstdc++` advice removed | Compiler Explorer: GCC 16.2 rejects `-flto=thin`; Clang 23.1 accepts the published line (`-O3 -march=x86-64-v3 -fno-omit-frame-pointer -g -flto=thin -fno-plt -DNDEBUG`) |
| 2 | Nothing said who owns build flags | Opening note: flags belong to the repository; these are proposals | `kit/.claude/rules/performance.md` |
| 3 | "No-alias information is free and checked ... LLVM gets `noalias` ... This routinely matters" | "checked", mechanism stated (aliasing blocks vectorization), no frequency claim | wording; marketing removed |
| 4 | "Field reordering by default packs structs" | "Field order is the compiler's choice by default" | https://doc.rust-lang.org/reference/type-layout.html (default representation: the order "does not have to be the same as the order in which the fields are specified") |
| 5 | "`std::simd` (C++26)" as mature C++ tooling | "(and `std::simd` in the C++26 draft)" | `cpp26.md` in `cpp-standards` |
| 6 | "Both compile through LLVM to the same instructions. A benchmark showing a 3x difference is almost always ..." | "With Clang, both languages go through the same LLVM optimizer ... A large difference is usually ..." | GCC is not LLVM; unsourced "3x" removed |
| 7 | C++ `axpy` used unqualified `size_t` with no include | `<cstddef>`, `std::size_t`; comment says `__restrict__` is a GCC/Clang extension | compiled on GCC 16.2 and Clang 23.1 (C++17) |
| 8 | Rust bounds-check list: four fragments with `{ ... }` placeholders and an undefined "line N" | One compilable function showing the four forms, each with its comment; a sentence that eliding the remaining checks is not guaranteed by the language | Playground stable: compiles (Clippy flags forms 2 and 3 as replaceable by iterators, which is the point of the ordering) |
| 9 | C++ PMR fragment (undeclared `Order`, `expected`, `T`) | A complete function plus a note on the upstream fallback of `monotonic_buffer_resource` | compiled and run on GCC 16.2 and Clang 23.1; https://en.cppreference.com/w/cpp/memory/monotonic_buffer_resource (upstream resource) - page not re-fetched; behaviour is the documented one |
| 10 | Rust allocation fragment used `bumpalo::collections::Vec` with no mention of a feature | Complete function; states that `bumpalo::collections` needs the `collections` feature and which lines could not be compiled here | Playground: with bumpalo 3.20.3 built without that feature the compiler reports "the item is gated behind the `collections` feature"; **the `mimalloc` and `bumpalo::collections` lines were not compiled** |
| 11 | "`std::hint::unlikely` (nightly)"; "`#[cold]` on the called function is the reliable stable route" | `std::hint::cold_path()` is stable; `likely`/`unlikely` are nightly-only | https://doc.rust-lang.org/std/hint/index.html ; `std::hint::cold_path()` compiled on stable 1.100 |
| 12 | "`#[repr(packed)]` (beware unaligned access UB)" | "taking a reference to a packed field is not allowed: copy the value or use `read_unaligned`" | https://doc.rust-lang.org/reference/type-layout.html |
| 13 | "can be 10-20% faster ... purely through front-end effects" | Mechanism kept, number removed, "measure it" | unsourced |
| 14 | "C++ exceptions: zero cost when not thrown; ~1-10 µs when thrown (unwinding, RTTI lookup)"; "Rust panic: unwinding by default (~µs) ... a process kill" | No figures; `-fno-exceptions` consequence stated; "process abort" | unsourced figures removed; `kit/.claude/rules/error-handling.md` for the libstdc++ behaviour |
| 15 | Row "Epoch reclamation: `folly::hazptr`, C++26 `std::hazard_pointer`" | Row "Safe memory reclamation", with the C++26 headers marked as draft and not shipped | hazard pointers are not epoch reclamation; `cpp26.md` |
| 16 | "`std::unordered_map` (node-based, pointer-chasing, mandated by the standard's iterator rules)" under "Avoid"; "`hashbrown` (which is `std::HashMap`)" | Row renamed "Question on a hot path"; reason corrected to reference stability across rehashing; "`std::collections::HashMap` (implemented with `hashbrown`)" | [unord.req]: rehashing invalidates iterators but not references or pointers to elements (https://eel.is/c++draft/unord.req - not re-fetched; consistent with `kit/.claude/skills/cpp-stl`) |
| 17 | FFI example: statements at top level, call outside any function; "A C++ exception escaping into Rust, or a Rust panic escaping into C++, is UB" | A compilable safe wrapper with a SAFETY comment; the unwinding rule stated exactly (panic at an `extern "C"` boundary aborts; a foreign exception entering through it is UB; only `"C-unwind"` permits unwinding; cross-language catching is undefined) | https://doc.rust-lang.org/nomicon/ffi.html#ffi-and-unwinding ; Playground stable (lib): compiles |
| 18 | "Signed overflow: defined as wrapping in release, panics in debug" | "never UB: panics when overflow checks are on (the debug default), wraps when they are off (the release default)" | https://doc.rust-lang.org/reference/expressions/operator-expr.html#overflow (not re-fetched; consistent with the `overflow-checks` profile key already in this file) |
| 19 | "Uninitialized reads: UB" | "UB through C++23; erroneous behaviour for automatic variables in the C++26 draft" | `cpp26.md` in `cpp-standards` |
| 20 | "-fsanitize=memory ... needs an instrumented libc++" | "Clang only, needs an instrumented standard library" | https://clang.llvm.org/docs/MemorySanitizer.html (not re-fetched) |

Checked and found correct: Cargo profile keys (`opt-level`, `lto = "fat"`, `codegen-units`,
`panic = "abort"`, `debug`, `overflow-checks`, `inherits`) and that `overflow-checks` is off by
default in release; `unsafe extern "C"` as the edition-2024 form; `[[likely]]`/`[[unlikely]]` are
C++20; `std::jthread` is C++20; `Send`/`Sync` paragraph; the sanitizer command lines.

Not verified (kept): the existence and one-line roles of `absl::flat_hash_map`,
`boost::unordered_flat_map`, `ankerl::unordered_dense`, `absl::InlinedVector`, `boost::intrusive`,
`absl::btree_map`, `folly::MicroLock`, `parking_lot`, `flume`, `slotmap`, `slab`, `bitvec`,
`fixedbitset`, `tinyvec`, `arrayvec`, `intrusive-collections`, `cxx`, `autocxx`, `bindgen`,
`cbindgen`.

Compile summary: 2 C++ blocks on GCC 16.2 and Clang 23.1; 4 Rust blocks, 3 compiled on stable, 1
not compilable on the Playground (crate and feature availability, as stated next to it).

## references/memory-and-cache.md

| # | Was | Now | Source |
|---|---|---|---|
| 1 | No statement about who runs the `/proc`, `/sys` and `mount` commands | Opening note: machine-wide, root, the user decides and runs them; the huge-page block is split into read-only commands and root commands | kit safety rules |
| 2 | "Rust reorders fields freely"; "default repr: compiler packs to 16" | "leaves the order to the compiler"; "field order is unspecified; rustc 1.100 lays this out in 16 bytes" | https://doc.rust-lang.org/reference/type-layout.html ; Playground: `size_of::<Good>()` is 16 and `size_of::<Bad>()` (repr(C)) is 24 on Rust 1.100 |
| 3 | C++ `Bad`/`Good` used `uint32_t` without a header | `<cstdint>`, `std::uint32_t`, and a `static_assert` of the two sizes | compiled on GCC 16.2, Clang 23.1, MSVC 19.51 |
| 4 | "Destructive interference size (64 B on most x86/Arm, 128 B on Apple silicon and where adjacent-line prefetching pairs lines)"; nothing on the C++17 constants except a comment | Definitions as in the standard, plus a paragraph on the two C++17 constants: header, macro, implementation-defined compile-time values, measured values, ABI consequence | https://en.cppreference.com/w/cpp/thread/hardware_destructive_interference_size ; Compiler Explorer (GCC 16.2 x86-64: 64/64; ARM64 GCC 16.2: 256/64). The Apple-specific figure was not verified and is replaced by "some cores use larger lines" |
| 5 | `struct alignas(64) Counter { std::atomic<uint64_t> v; char pad[64 - sizeof(...)]; };` (the manual pad is redundant: `alignas` already rounds the size up) | `struct alignas(64) Counter { std::atomic<std::uint64_t> v{0}; };` with a `static_assert` on size and alignment | compiled on the three compilers (MSVC with `/wd4324`) |
| 6 | "CachePadded<T> does this portably and picks 128 where appropriate" | "with a per-architecture alignment" | not verified in detail |
| 7 | "`perf c2c` ... the single best tool for this problem on Linux/x86" | "the tool built for this problem on Linux" | superlative and the x86 restriction removed (not verified) |
| 8 | "`std::aligned_alloc`" untagged | Tagged C++17, with its size rule and that MSVC's library does not provide it | https://en.cppreference.com/w/cpp/memory/c/aligned_alloc (not re-fetched; stated in the page's notes) |
| 9 | "This often halves bytes/element for a two-line change"; "1-3 MiB/core"; BLAS "beats hand-blocking by a wide margin" | Removed or reworded without numbers | unsourced |
| 10 | Allocator section: "it takes locks ... long tail"; "good tail behaviour", "excellent introspection/profiling", "often the easiest win" | States the mechanism for any general-purpose allocator and that the table is a list of starting points to measure | marketing wording removed |
| 11 | PMR and bumpalo fragments presented as complete | Marked as fragments, pointing at the compiled function in `dual-language-idioms.md`; the bumpalo feature named | see that file's rows 9 and 10 |
| 12 | Huge-page block mixed shell commands and C calls in one `bash` block, with `mmap(..., MAP_HUGETLB ...)` | Shell commands and C calls separated; the `mmap` call written out | https://docs.kernel.org/admin-guide/mm/transhuge.html (values of `enabled`; khugepaged); https://docs.kernel.org/admin-guide/sysctl/vm.html (`nr_hugepages`) |
| 13 | NUMA example: a C fragment with an undeclared `f` and `N`, the bug only | Complete C17 translation unit with the bug and the fix (parallel first touch with the same static schedule), plus the note that it needs pinned threads | compiled with `-std=c17 -fopenmp -Wall -Wextra -Wpedantic -Werror` on GCC 16.2 and Clang 23.1 |
| 14 | Streaming stores: "this alone removes 1/3 of traffic on a pure-write kernel" | "a fill then moves one line per line written instead of two, a copy two instead of three"; ISA and alignment requirement of `_mm512_stream_ps` added | arithmetic; https://doc.rust-lang.org/core/arch/x86_64/fn._mm512_stream_ps.html |
| 15 | `likwid-perfctr -g MEM_DP ./app` | `-C 0-7` added and a note to check the tool's help | LIKWID syntax **not verified** against its documentation in this review |
| 16 | `dtlb_load_misses.walk_active` as the general counter | Generic `dTLB-load-misses` first, the Intel event named as Intel's | the event name is Intel-specific |

Checked and found correct: the layout decision tree; AoS/SoA/AoSoA descriptions; padding arithmetic
(24 and 16 bytes, confirmed by compilation and by `scripts/struct_layout.py`); `MAP_HUGETLB`,
`MADV_HUGEPAGE`, `MAP_POPULATE`; first-touch policy; `numactl --cpunodebind/--membind/--interleave`
(not re-fetched); Kubernetes `hugepages-2Mi` as a pre-allocated resource
(https://kubernetes.io/docs/tasks/manage-hugepages/scheduling-hugepages/).

Compile summary: 2 C++ blocks on three compilers, 1 C block on GCC and Clang, 2 Rust blocks on
stable; 4 blocks are marked fragments or comments and are not compiled alone.

## references/computer-architecture.md

No code blocks. This file is mostly numbers about hardware, and almost none had a source.

| # | Was | Now | Source |
|---|---|---|---|
| 1 | Specific figures throughout stated as facts: "6-8" slots per cycle, "IPC > 2 is healthy ... IPC < 0.7 nearly always means", "~15-20 cycles per mispredict", "4-6x slowdown", "~10-16 outstanding line fills", "typically 10-20 GB/s per core", "~1-3 µs" minor fault, "8-32 iterations" prefetch distance, "~20-50 cycles", "tens to hundreds of nanoseconds per write", "factor of ~2", "~90 ns / ~180 ns", "20% slower", "1/8 of peak FLOPS" | A note at the top says every such figure is an order-of-magnitude illustration and where exact values come from; each figure is coarsened to an order of magnitude or removed | no primary source for the values as stated |
| 2 | Memory hierarchy ladder with ranges presented as the hierarchy | Same ladder, coarsened and labelled | as above |
| 3 | "`-ffast-math` / `-Cffast-math` style flags" | "`-ffast-math` (GCC and Clang; Rust has no such flag)" | rustc has no fast-math codegen option (https://doc.rust-lang.org/rustc/codegen-options/index.html - not re-fetched) |
| 4 | "the page table (4 levels on x86-64 ...)"; "an L2 TLB of ~2-3K entries covers ~8-12 MiB"; "~4-6 GiB" with 2 MiB pages | 4 levels, 5 with LA57; the arithmetic for a 2048-entry TLB (8 MiB, 4 GiB) with the caveat that entry counts differ | arithmetic; https://docs.kernel.org/arch/x86/x86_64/5level-paging.html (not re-fetched) |
| 5 | "`core::intrinsics::prefetch_*`" as the Rust prefetch | `core::arch::x86_64::_mm_prefetch` (stable), with the intrinsics named as nightly-only | https://doc.rust-lang.org/core/arch/x86_64/fn._mm_prefetch.html (not re-fetched; same module as the intrinsics verified for the SIMD file) |
| 6 | "Fix by padding ... (`std::hardware_destructive_interference_size` in C++, `#[repr(align(64))]`/`#[repr(align(128))]` in Rust; use 128 B on Apple silicon ...)" | `alignas(64)`, with the C++17 constant described as a compile-time guess and a pointer to `memory-and-cache.md` §4 | see that file's row 4 |
| 7 | "An atomic RMW (`lock xadd`, `cas`, `ldaxr/stlxr`) ... `seq_cst` stores on x86 compile to `xchg`/`mfence`-like behaviour" | Instruction names per architecture: `lock xadd` / `lock cmpxchg` on x86; `ldaxr`/`stlxr` loop or LSE `casal` on AArch64; `xchg` (or `mov` + `mfence`) for a seq_cst store | generated code on Compiler Explorer: GCC 16.2 x86-64 (`lock xadd`, `lock cmpxchg`, `xchg`), ARM64 GCC 16.2 (`ldaxr`/`stlxr` with `-march=armv8-a -mno-outline-atomics`; `ldaddal`, `casal` with `-march=armv8.1-a`) |
| 8 | Section 9 table: "Intel Xeon 7 'Diamond Rapids' up to 256 P-cores, ~1.28 GB LLC, ~1.6 TB/s, 128 PCIe Gen6, 2027, 3D-stacked L3", "AMD EPYC 9006 'Venice' ... ~1.6 TB/s, up to ~1 GB L3", "Arm Neoverse V-series (Graviton, AGI-class, Grace) 96-136+", "NVIDIA Grace / Vera" row, "AVX-512 with full 512-bit datapath on Zen 5" | A shorter table limited to core counts, channel counts and ISA families, with a bold caveat that it comes from vendor announcements and was not checked against data sheets; unreleased parts are marked "announced" | trade-press reports only (for example https://phoronix.com/review/amd-epyc-9006-venice , https://www.storagereview.com/news/amd-6th-gen-epyc-venice-256-cores-1-6tb-s-and-the-first-pcie-gen-6-server-cpu ): **unconfirmed against a primary source**, hence the caveat and the removal of cache sizes, bandwidth figures and PCIe counts |
| 9 | "AVX-512 is broadly available on server x86 again (and Zen 5 executes it at full width), AVX10.2 unifies the subsets going forward" | Neutral statement of availability; AVX10.2 "announced" | as above |

Checked and found correct: the front-end / back-end split and the two failure shapes; latency versus
throughput of an instruction and the accumulator argument (4-cycle latency with two units gives 8
independent chains: 4 / 0.5); in-order retirement; 64-byte lines and the SoA argument (4 of 64 bytes
is 6.25%); set-associativity conflicts at power-of-two strides; first-touch placement; MESI/MOESI
description; the cycle-budget arithmetic in section 10 (1.5e9 cycles, 1.5 cycles per element;
400 GB/s over 64 cores at 3 GHz is 2.08 bytes per cycle per core, so 16 bytes need 8 cycles).

## references/os-and-kernel-tuning.md

| # | Was | Now | Source |
|---|---|---|---|
| 1 | Commands that change kernel parameters, sysctls, `/proc` and `/sys`, governors, IRQ affinity, NIC settings and services were presented as steps to run | An opening section says who runs them (the user), that they are machine-wide and mostly root-only, and which commands are read-only; the frequency, memory and IRQ blocks are split or headed accordingly | `kit/.claude/braniac/BRANIAC.md`; task instruction for this review |
| 2 | `isolcpus=... # remove from the scheduler's load balancing and IRQ routing`; no mention of kernel configuration | Comments follow the kernel text: isolate from SMP balancing (`domain`) and from managed interrupts (`managed_irq`); `nohz_full` needs `CONFIG_NO_HZ_FULL=y`; CPUs in `nohz_full` have their RCU callbacks offloaded automatically; `irqaffinity` is the default mask | https://raw.githubusercontent.com/torvalds/linux/master/Documentation/admin-guide/kernel-parameters.txt (`isolcpus=` "Format: [flag-list,]<cpu-list>", flags `nohz`, `domain`, `managed_irq`; `irqaffinity=` "Set the default irq affinity mask"; `rcu_nocbs[=cpu-list]`; `nohz_full=`); https://docs.kernel.org/timers/no_hz.html |
| 3 | "`nohz_full` only removes the tick when exactly one runnable task is on the core" | Kept, plus the residual tick of about one per second and the need for at least one housekeeping CPU | https://docs.kernel.org/timers/no_hz.html |
| 4 | C++ affinity fragment without headers; Rust `core_affinity` call with its result ignored | Complete C++ function (headers, checked return); the Rust line binds the `bool` result and says it was not compiled here | compiled and run on GCC 16.2 and Clang 23.1 (Compiler Explorer, Linux); https://docs.rs/core_affinity/latest/core_affinity/ (0.8.3: `set_for_current`, `CoreId`; the signature was not shown on the fetched page: **the `bool` return is unconfirmed**) |
| 5 | "`SCHED_OTHER` (CFS/EEVDF)"; "`sched_ext` ... modern kernels" | Kernel versions named (EEVDF in 6.6, `sched_ext` in 6.12) | from memory of the kernel release notes; **not re-fetched** |
| 6 | `chrt -d ...` without units | Comment gives the units (nanoseconds) and that the priority is 0 | https://man7.org/linux/man-pages/man1/chrt.1.html |
| 7 | "keep `kernel.sched_rt_runtime_us` at its default (950000, i.e. 95%)" | Same, with the period and the meaning of -1 | https://docs.kernel.org/scheduler/sched-rt-group.html |
| 8 | `ethtool -N ... action 8  # steer to queue/core 8` | "steer the flow to RX queue 8 (then bind that queue's IRQ to the consuming core)"; `-X equal 4` explained | https://man7.org/linux/man-pages/man8/ethtool.8.html (`action`: the RX queue; `equal N`: first N receive queues) |
| 9 | `cpupower idle-set -D 0   # disable deep C-states` | `-D 10` with the correct meaning (disables every state whose latency is at least the value; 0 disables all) and the undo command `-E` | https://raw.githubusercontent.com/torvalds/linux/master/tools/power/cpupower/man/cpupower-idle-set.1 |
| 10 | "`echo 0 > .../cpufreq/boost  # AMD: disable boost`" | "where the cpufreq driver offers a boost file" | the file is a cpufreq-core attribute, not AMD-specific (https://docs.kernel.org/admin-guide/pm/cpufreq.html - not re-fetched) |
| 11 | "`swapoff -a   # or vm.swappiness=0`" | States that `vm.swappiness=0` does not disable swap | https://docs.kernel.org/admin-guide/sysctl/vm.html ("the kernel will not initiate swap until the amount of free and file-backed pages is less than the high watermark") |
| 12 | THP lines without the accepted values | Values listed | https://docs.kernel.org/admin-guide/mm/transhuge.html |
| 13 | In-process fragment `mmap(..., MAP_POPULATE, ...)` | A complete function with checked results and what each call needs | compiled and run on GCC 16.2 and Clang 23.1 |
| 14 | `perf stat ... -p <tid>` | `-t <tid>` | https://man7.org/linux/man-pages/man1/perf-stat.1.html (`-p` process id, `-t` thread id) |
| 15 | "shorten `cpu.cfs_period_us`" in a cgroup v2 section | The cgroup v2 interface: the second field of `cpu.max`; the v1 name is named as such | https://docs.kernel.org/admin-guide/cgroup-v2.html (`cpu.max`: "$MAX $PERIOD", default "max 100000") |
| 16 | "`grep nr_involuntary_switches /proc/<pid>/status`" | `grep ctxt_switches /proc/<pid>/status` (fields `voluntary_ctxt_switches`, `nonvoluntary_ctxt_switches`) | https://man7.org/linux/man-pages/man5/proc_pid_status.5.html |
| 17 | `IORING_SETUP_SQPOLL ... zero syscalls in steady state`; `IORING_SETUP_IOPOLL: busy-poll completions for NVMe ⇒ lowest storage latency` | The wake-up condition (`IORING_SQ_NEED_WAKEUP` after `sq_thread_idle`) and that IOPOLL still polls through `io_uring_enter` | https://man7.org/linux/man-pages/man2/io_uring_setup.2.html |
| 18 | Timing figures: "~20-25 ns", "~10-15 ns", "~5 ns with ~1-4 ms resolution", "~50-100 ns", "~1-3 µs", "~1.5-3 µs", "each one takes microseconds", "tens of µs", "days instead of quarters", "twelve entries ... 1-in-12" | Orders of magnitude or removed; the tick-resolution statement for the coarse clock is kept as a mechanism; the count is "more than a dozen" (the list has 14 lines) | unsourced figures; counting |
| 19 | "`tuned-adm profile latency-performance` (or `realtime`)" | Says it depends on the distribution shipping TuneD and that it is still a machine-wide change by the user | TuneD profile names **not re-fetched** |

Checked and found correct against the sources above: `cpu.stat` fields `nr_periods`, `nr_throttled`,
`throttled_usec`; `cpu.max` format; `memory.max`, `memory.events` (`high`, `max`); the throttling
example (200 ms of quota used in 40 ms leaves 60 ms stopped); `/sys/devices/system/cpu/isolated`
and `nohz_full` as read-only checks (not re-fetched); `mlockall`, `MAP_POPULATE`,
`MADV_HUGEPAGE`.

Not verified (kept): `intel_pstate/no_turbo`, `kernel.numa_balancing`, `MALLOC_TRIM_THRESHOLD_`,
jemalloc `retain` and `muzzy_decay_ms`, `SO_BUSY_POLL`, `MSG_ZEROCOPY`, the bcc tool names with the
`-bpfcc` suffix, the bpftrace one-liner, the descriptions of DPDK, Onload, AF_XDP and VFIO, the
Rust io_uring crates.

## references/profiling-methodology.md

| # | Was | Now | Source |
|---|---|---|---|
| 1 | "Permissions (needed once ...)": `sysctl -w kernel.perf_event_paranoid=1`, `sysctl -w kernel.kptr_restrict=0` as steps | Read the current values; the two `sysctl` lines are comments marked as the administrator's machine-wide change, with what each exposes; `git clone` of pmu-tools replaced by a pointer and the note that fetching it is the user's decision | kit safety rules |
| 2 | `perf record -F 999 -g --call-graph dwarf` with a garbled comment | `--call-graph dwarf` and `-g` each with the correct trade-off | perf-record man page (not re-fetched) |
| 3 | "(x86; the definitive false-sharing tool)" | "(the false-sharing tool)" | restriction and superlative not verified |
| 4 | "Frame pointers cost roughly 1%" | Mechanism, and "measure it once for your code" | unsourced |
| 5 | AMD: `AMDuProfCLI collect --config tbp --output-dir out ./app`, `--config pipeline_util` | `perf stat -M PipelineL1` / `PipelineL2` for Zen; uProf: list the predefined configurations, collect with `--config tbp -o out` | https://raw.githubusercontent.com/torvalds/linux/master/tools/perf/pmu-events/arch/x86/amdzen4/pipeline.json (metric groups `PipelineL1`, `PipelineL2`); AMD uProf user guide 57368 on docs.amd.com (`AMDuProfCLI info --list collect-configs`, `collect --config tbp -o <dir>`). `pipeline_util` was **not found** in the guide's examples: removed |
| 6 | Arm: `perf stat -M topdown_L1` | `perf stat -M TopdownL1`; added `perf list metricgroup` to see what the CPU offers | https://raw.githubusercontent.com/torvalds/linux/master/tools/perf/pmu-events/arch/arm64/sbsa.json (`"MetricGroup": "Default;TopdownL1"`) |
| 7 | bpftrace uprobe on `/lib/.../libpthread.so` | Comment noting the symbol is in `libc.so.6` since glibc 2.34 | glibc 2.34 release notes (not re-fetched) |
| 8 | "`cargo install dhat → dhat-rs feature in the binary`" | "add the `dhat` crate as a dependency and install its allocator in the binary" (`dhat` is a library, not an installable tool) | https://docs.rs/dhat (not re-fetched) |
| 9 | "Arm Forge (MAP, DDT)" | "Linaro Forge (MAP, DDT; named Arm Forge until 2023)" | https://www.linaroforge.com/ (timeline: Allinea 2009, Arm Forge 2016, Linaro Forge 2023) |
| 10 | `likwid-perfctr -g MEM_DP -m ./app` ... "the shortest path" | `-C <cpus>` added; "a short path" | LIKWID syntax not verified |
| 11 | Continuous profiling paragraph: "Pyroscope 2.0 (April 2026) added stateless queries and metrics-from-profiles ... the signal reached public alpha in early 2026 with a Profiling Data Model v2, but the wire format is still moving ... send profiles to Pyroscope or Parca today" | What the sources say: Pyroscope 2.0 made the new storage architecture the default (profiles written directly to object storage); the OpenTelemetry Profiles signal is in public alpha, converts to and from pprof without loss, ships an eBPF profiler as a Collector receiver, and is not for critical production workloads | https://grafana.com/docs/pyroscope/latest/release-notes/v2-0/ ; https://opentelemetry.io/blog/2026/profiles-alpha/ . "stateless queries", "metrics-from-profiles" and "Data Model v2" are not on those pages: removed |
| 12 | "eBPF sampling profilers target ~1% CPU" | No figure; "measure it on your own workload" | unsourced |
| 13 | Nsight Systems `--trace=mpi,nvtx,cuda,nccl` | Kept (valid), with `--mpi-impl` | https://docs.nvidia.com/nsight-systems/UserGuide/index.html (`-t` values include `cuda`, `nvtx`, `osrt`, `mpi`, `nccl`; `--mpi-impl` `openmpi` or `mpich`) |
| 14 | "Percentages from 300 samples have ±several-point error bars"; "can consume tens of percent of CPU" | The binomial figure (about ±5 points at 50% of 400 samples, 95%); "a large share of a core" | arithmetic: 1.96 x sqrt(0.25/400) = 0.049 |

Checked and found correct: `perf stat --topdown`, `-M` (https://man7.org/linux/man-pages/man1/perf-stat.1.html);
`perf stat -M TopdownL1`/`TopdownL2` group names; the TMA tree; the reading checklist; `perf c2c`,
`perf mem`, `perf sched`, `perf lock`, `perf trace`, `perf annotate` exist as perf subcommands (not
re-fetched individually).

Not verified (kept): FlameGraph script names, `cargo flamegraph`, Hotspot, heaptrack, Valgrind
tools, the descriptions of VTune, Advisor, uProf, Nsight Compute, Streamline, HPCToolkit, Score-P,
TAU, Caliper, mpiP, Darshan, Parca.

## references/gpu-and-accelerators.md

No compiled examples (no GPU toolchain available to the review).

| # | Was | Now | Source |
|---|---|---|---|
| 1 | **Bank-conflict example was inverted**: `float tile[32][32]; tile[threadIdx.y][threadIdx.x] ← column access: all in one bank`. With `x` as the fast index a warp reads 32 consecutive words, which are 32 different banks: no conflict | `tile[threadIdx.x][threadIdx.y]`: the 32 addresses are 32 words apart and fall in one bank; the padding explanation matches | arithmetic on "32 banks, 4 bytes wide": address `32x + y` words is bank `y` for every `x`; with a row length of 33, `33x + y` is bank `(x + y) mod 32`. The bank count itself is from NVIDIA's CUDA documentation, **not re-fetched** |
| 2 | Figures without a source: "~400-800 cycles", "routinely worth 5-10x", "~100x lower latency", "20-30% of peak", "~3-10 µs per kernel", "50 tiny kernels", "an order of magnitude", "Hand-written GEMM rarely beats CUTLASS", "a leading dimension of 4095 can silently fall back to a slow path", "by a wide margin" | Removed or reduced to the mechanism; an opening note says why | unsourced |
| 3 | "PCIe Gen4 x16 ~25 GB/s effective, Gen5 x16 ~50 GB/s"; "UALink 1.0 ... 800 Gb/s per x4 port" | Raw rates with the arithmetic (16 GT/s x 16 lanes x 128/130 = 31.5 GB/s per direction; 63 GB/s for 5.0); UALink with its publication dates and that nothing ships yet | arithmetic; https://en.wikipedia.org/wiki/UALink and the consortium's April 2026 announcement as reported by https://www.hpcwire.com/off-the-wire/ualink-consortium-publishes-4-specifications-defining-in-network-compute-chiplets-manageability-and-200g-performance/ (secondary sources) |
| 4 | "NVLink 5 ~1.8 TB/s aggregate per GPU" | "1.8 TB/s per GPU as stated by NVIDIA" | NVIDIA product material, **not re-fetched: unconfirmed** |
| 5 | "`__ldg`/`const __restrict__` routes reads through the read-only path" | "`const` with `__restrict__` lets the compiler assume read-only data does not alias written data" | the "read-only path" claim was not verified |
| 6 | "128-256 threads is a good default"; "Volkov's work" | Attributed (NVIDIA's guidance; Volkov, GTC 2010) and "tune" | from memory of the CUDA Best Practices Guide and the talk title; **not re-fetched** |
| 7 | "`cudaHostAlloc`" | "`cudaHostAlloc` or `cudaMallocHost`" | CUDA runtime API (not re-fetched) |
| 8 | SYCL "via Codeplay plugins"; stdpar "`nvc++ -stdpar`"; HIP "`hipify`" | "a Khronos standard (SYCL 2020) ... Codeplay oneAPI plugins"; "`nvc++ -stdpar=gpu`"; "the HIPIFY tools" | vendor documentation, not re-fetched |
| 9 | "AMD equivalents: rocprof / Omniperf / Omnitrace" | Current names: rocprofv3, ROCm Compute Profiler (formerly Omniperf), ROCm Systems Profiler (formerly Omnitrace) | https://rocm.docs.amd.com/projects/rocprofiler-systems/ (seen in search results; page not fetched) |
| 10 | `nsys profile -t cuda,nvtx,osrt,mpi,nccl` | Kept, with the `--mpi-impl` note | https://docs.nvidia.com/nsight-systems/UserGuide/index.html |

Checked and found correct: the SAXPY roofline arithmetic (2 FLOPs, 12 bytes, AI 0.167; 60 TFLOP/s
over 3 TB/s gives a ridge of 20; 0.167 x 3 TB/s = 500 GFLOP/s); `NCCL_DEBUG=INFO`,
`NCCL_TOPO_DUMP_FILE` (https://docs.nvidia.com/deeplearning/nccl/user-guide/docs/env.html).

Not verified (kept): `NCCL_ALGO`, the `all_reduce_perf` options, `ncu --set full|roofline -k`,
`cudaOccupancyMaxActiveBlocksPerMultiprocessor`, `-maxrregcount`, `__launch_bounds__`,
`--default-stream per-thread`, `cudaMemPrefetchAsync`, `cudaMemAdvise`, the Nsight Compute stall
names, TF32, MIG/MPS behaviour, the Rust crate descriptions (`cudarc`, `cust`, `rust-cuda`,
`rust-gpu`, `wgpu`). This file had a read-through with spot checks, not a claim-by-claim check.

## references/latency-budgets-and-tails.md

| # | Was | Now | Source |
|---|---|---|---|
| 1 | "For a single server with random arrivals ... W_queue = W_service · ρ/(1-ρ)" | Names the model (M/M/1: Poisson arrivals, exponential service) and defines S and ρ | standard result; consistent with the Pollaczek-Khinchine formula in the same file with C² = 1 |
| 2 | "A 20% faster implementation moves ρ from 0.95 to 0.79 and cuts latency by ~4x ... The same 20% at ρ = 0.4 does almost nothing" | "1.2x the throughput ... about 5x" with the arithmetic (20 S to 4.0 S); the ρ = 0.4 case as numbers (1.67 S to 1.25 S) | arithmetic with S/(1-ρ) |
| 3 | "halving service-time variability helps as much as reducing utilization ... C² of 0.5 and 5.0 ... differing by 3.7x" | "variability multiplies the queueing delay just as utilization does ... differing by 4x" | (1 + 5)/2 divided by (1 + 0.5)/2 = 4.0 |
| 4 | "At fan-out 100, your p99 server latency IS your median user latency" | "more than half of user requests wait for at least one server that is slower than its own p99" | 1 - 0.99^100 = 63% |
| 5 | "This is Dean and Barroso's 'The Tail at Scale' result" | Citation completed (CACM, 2013) and the independence assumption stated | Dean and Barroso, Communications of the ACM 56(2), 2013 (not re-fetched) |
| 6 | **Budget example: "shard p99.9 must be < 12 ms" and "The shard requirement is a p99.9"** for 20 shards and a 1% target | p99.95, with the arithmetic and what p99.9 would give (2%) | 1 - 0.99^(1/20) = 0.000502; 1 - 0.999^20 = 1.98% |
| 7 | Worked example step 4: "p ≤ 0.00084 ⇒ each shard needs its 5 ms bound at p99.9" | "about p99.92 ... (p99.9 alone gives 1.2%)" | 1 - 0.99^(1/12) = 0.000837; 1 - 0.999^12 = 1.19% |
| 8 | Worked example step 2 applied the single-server formula to 16 cores without saying so | States the assumption (one queue per core, the pessimistic case; a shared queue waits less) | M/M/c against c separate M/M/1 queues |
| 9 | Step 5: "a single node loss among 4 raises ρ to 0.83 and roughly doubles queue wait" | "ρ/(1-ρ) goes from 1.67 to 5.0: the mean queue wait triples" | arithmetic |
| 10 | Hedged requests: "Costs a few percent of extra load and can cut p99 dramatically" | "By construction this adds about 5% extra requests; the gain at the tail has to be measured" | a hedge sent after the p95 delay is sent for about 5% of requests |
| 11 | "For independent stages the sum's tail is usually lower than the sum of tails; for correlated stages ... it can be higher" | "below the sum of the p99s ... when the stages are slow together it approaches that sum" (it cannot exceed it for comonotone stages) | quantiles are additive for comonotone variables |
| 12 | "where the first 10x lives"; "p99 is the second-slowest sample" | "where the largest gain is"; "the nearest-rank p99 is the second-slowest sample" | wording |

Checked and found correct: Little's law examples (50,000/s x 2 ms = 100 in flight; 32 threads at
2 ms cap at 16,000/s); the ρ/(1-ρ) table; Pollaczek-Khinchine mean wait
W = ρ/(1-ρ) x (1 + C²)/2 x E[S]; 1 - (1 - p)^N for N = 10, 100, 1000 (9.6%, 63%, 99.996%); the budget
sum (18 ms, 7 ms headroom, 28%); 1 - 0.99^20 = 18%; worked example steps 1 and 3 (10 cores, ρ 0.625,
417 µs, 1.46 ms); CoDel's head drop; the reference to `benchmarking-and-statistics.md` §4 (that
section is "Latency measurement and coordinated omission").

## references/parallel-and-distributed-hpc.md

| # | Was | Now | Source |
|---|---|---|---|
| 1 | "C++26 `std::execution` senders for structured async ... also targets GPUs via stdexec" presented as available | C++17 parallel algorithms; senders marked as C++26 draft that no standard library ships, with stdexec as the reference implementation | `cpp26.md` in `cpp-standards` |
| 2 | rayon fragment with undefined `data` and `kernel`; "safe by construction" | Complete function; "data races are rejected at compile time by `Send`/`Sync` bounds" | Playground stable with rayon 1.12: compiles, Clippy-clean |
| 3 | MPI block looked like code but has elided arguments | First line says it is an API sketch and not a compilable unit | not compiled (no MPI on Compiler Explorer) |
| 4 | "`MPI_THREAD_FUNNELED` (only the main thread calls MPI) ... `MPI_THREAD_MULTIPLE` ... slower in most implementations" | The four levels in order with their meaning (FUNNELED: only the thread that initialized MPI); "it can cost more" | https://docs.open-mpi.org/en/main/man-openmpi/man3/MPI_Init_thread.3.html and `MPI_Query_thread` (implementation documentation; the MPI 4.1 report page for the section could not be located by URL) |
| 5 | Eager/rendezvous: "`MPICH_GNI_MAX_EAGER_MSG_SIZE` / `FI_OFI_RXM_BUFFER_SIZE` / UCX's `UCX_RNDV_THRESH` ... a real, cheap win"; "a rendezvous negotiates a zero-copy RDMA transfer" | One example variable (`UCX_RNDV_THRESH`), "look up the variable for your MPI library and fabric, and measure"; "which can then be zero-copy" | the first two variable names were not verified: removed; `UCX_RNDV_THRESH` kept from memory, **not re-fetched** |
| 6 | Figures without a source: "~1-3 µs each", "8-64 KiB", "costs 20-50%", "~1.5-3 µs", "2-3x slower", "often 10x", "90% of runtime" | Removed or replaced by "measure with the OSU micro-benchmarks" | unsourced |
| 7 | Interconnect table: "NVLink 5 ... hundreds of GB/s to TB/s per GPU"; "UALink ... up to 1024 accelerators in a pod; the open answer to NVLink"; "LingQi, Tofu-D" | Neutral NVLink row; UALink with dates and "no shipping products as of 2026-11"; LingQi and Tofu D tied to the systems that use them | https://top500.org/lists/top500/2026/06/ (LineShine: LingQi; Fugaku: Tofu interconnect D; JUPITER: InfiniBand NDR200; Frontier, Aurora, El Capitan: Slingshot-11); UALink as in the GPU file |
| 8 | "`hwloc`/`netloc`"; "Parallelstore"; "ADIOS2 is the strongest ..." | "`hwloc`"; "Managed parallel file systems in the cloud"; neutral ADIOS2 description | product claims not verified |

Checked and found correct: Amdahl, Gustafson and USL formulas and N* = sqrt((1 - σ)/κ) (also
exercised in `scripts/scaling_analysis.py`); Young/Daly: sqrt(2 x 60 x 21600) = 1610 s and
sqrt(2 x 60/21600) = 7.5%; `--signal=B:USR1@120` and `--requeue`
(https://slurm.schedmd.com/sbatch.html); `--switches`.

Not verified (kept): the OpenMP environment variable values (`OMP_PROC_BIND=close|spread`,
`OMP_PLACES=cores`, `OMP_WAIT_POLICY=active`; the OpenMP 5.2 chapter index was fetched, the value
lists were not on that page), MPI function names in the sketch, the collectives cost table,
`lfs setstripe -c 8 -S 4M`, OSU benchmark names, `ibstat`/`ib_write_bw`/`ucx_info`/`fi_info`,
Ultra Ethernet 1.0 (June 2025), AWS EFA/SRD, SHARP, SCR/VeloC. Read-through with spot checks.

## references/schedulers-and-clusters.md

| # | Was | Now | Source |
|---|---|---|---|
| 1 | "Slurm manages the majority of TOP500 machines ... Current release line: 26.05 (May 2026), with 25.11 still supported; major releases every six months, supported 18 months. SchedMD's products are now backed by NVIDIA" | Version-neutral: how releases are numbered, that the site's release notes in November 2026 are those of 26.11, and the acquisition as announced | https://slurm.schedmd.com/release_notes.html (release notes for 26.11); https://blogs.nvidia.com/blog/nvidia-acquires-schedmd (15 December 2025). The cadence and 18-month support statements were not found: removed |
| 2 | Reason code `AssocGrpCPULimit` | `AssocGrpCpuLimit` | https://slurm.schedmd.com/job_reason_codes.html |
| 3 | `--gpu-bind=closest # bind each rank to its topologically nearest GPU`; `--switches=1@30:00 # place within one switch group` | Wording of the manual: "closest" binds each task to the closest GRES; `--switches` is the maximum count of leaf switches and needs a tree topology | https://slurm.schedmd.com/sbatch.html (`--tres-bind`, `--switches=<count>[@max-time]`, `--signal=[{R|B}:]<sig_num>[@sig_time]`, `--requeue`, `--array ...%N`, heterogeneous-job colon syntax, `--hint=nomultithread`, `--mem-bind=local`, `--distribution`) |
| 4 | `srun --cpu-bind=cores --accel-bind=gn ./app` | `--accel-bind=gn` removed | https://slurm.schedmd.com/srun.html : `--cpu-bind` `verbose` and `cores` confirmed; the `--accel-bind` entry was not reached in the fetched part: **unconfirmed, removed** |
| 5 | "Wrong binding ... routinely costs 20-50%" | "costs performance" | unsourced |
| 6 | Slinky: "v1.0.0 released November 2025"; "`Cluster` and `NodeSet` CRDs; can autoscale Slurm compute nodes in response to Slurm queue load"; "Go client", "Prometheus exporter (the metric source for autoscaling)"; the `dra-driver-cpu` paragraph; "the most common deployment failure" | Custom resources as the README lists them (`Controller`, `NodeSet`, `LoginSet`, `Accounting`, `RestApi`, `Token`; `Cluster` is defunct), scale-to-zero NodeSets driven by an HPA, the Slurm version the 1.x releases require; the unverified items removed | https://github.com/SlinkyProject/slurm-operator (README) |
| 7 | "`requests == limits` for every resource ⇒ Guaranteed ... `Burstable` and `BestEffort` pods are evicted first" | The documented criteria (CPU and memory, every container, set and equal) and eviction order; exclusive CPUs need an integer CPU request | https://kubernetes.io/docs/concepts/workloads/pods/pod-qos/ ; https://kubernetes.io/docs/tasks/administer-cluster/cpu-management-policies/ |
| 8 | "A pod with `limits.cpu: 2` that runs 4 threads for 60 ms is frozen for the remaining 40 ms" | 4 busy threads use 200 ms of quota in 50 ms; stopped for the remaining 50 ms | arithmetic |
| 9 | Huge-page YAML mixed container-level and pod-level keys; "hugepages are NOT counted in memory; both are required" | Marked as two fragments; comments state the documented rules (requests equal limits; a memory or CPU request is required alongside) | https://kubernetes.io/docs/tasks/manage-hugepages/scheduling-hugepages/ |
| 10 | DRA: "the ecosystem consolidated around it during 2026 (NVIDIA and Google donated their GPU/TPU DRA drivers to the community; Kueue gained DRA-aware quota accounting; KAI Scheduler emerged ...)" | GA in Kubernetes 1.34 as `resource.k8s.io/v1`; availability depends on the vendor's driver | https://kubernetes.io/blog/2025/09/01/kubernetes-v1-34-dra-updates/ ("Kubernetes v1.34: DRA has graduated to GA"); the ecosystem claims were not verified: removed |
| 11 | **DRA manifest did not match the `v1` API**: `deviceClassName` and `selectors` directly under the request, and a CEL expression comparing an attribute `memory >= 80` | Request nested under `exactly:`; capacity compared as a quantity; comment that class and names come from the driver | https://kubernetes.io/docs/tasks/configure-pod-container/assign-resources/allocate-devices-dra/ (example with `exactly:`, `device.capacity["driver.example.com"].memory == quantity("64Gi")`). **Not validated against an API server**; the `compareTo(...) >= 0` form follows the Kubernetes CEL quantity functions and was not tested |
| 12 | MPS: "shared context, no memory isolation" | "processes share the GPU concurrently; weaker fault and memory isolation than MIG" | NVIDIA MPS documentation, not re-fetched; the absolute statement was softened |
| 13 | Kueue manifest `apiVersion: kueue.x-k8s.io/v1beta1`; "DRA-aware quota. The Kubernetes-native answer to ..."; KAI Scheduler "CNCF sandbox ... topology-aware placement, DRA integration" | `v1beta2` (with a note for older releases); unverified Kueue and KAI claims removed | https://kueue.sigs.k8s.io/docs/concepts/cluster_queue/ (examples use `kueue.x-k8s.io/v1beta2`) |
| 14 | KEDA: "scales to zero, which the HPA cannot do"; kafka trigger without `bootstrapServers` and `consumerGroup`; `aws-sqs-queue` without `awsRegion`; "KEDA core is built with `CGO_ENABLED=0` and cannot link NVML directly" | "does not do by default"; trigger metadata completed; defaults of `pollingInterval`, `cooldownPeriod`, `maxReplicaCount` noted; the build claim removed | https://keda.sh/docs/latest/reference/scaledobject-spec/ (KEDA 2.21: defaults 30 s, 300 s, 0, 100); https://keda.sh/docs/latest/reference/scaledjob-spec/ ; https://www.cncf.io/projects/keda/ (graduated 22 August 2023). The trigger metadata keys are from the scaler pages, **not re-fetched** |

Checked and found correct: kubelet settings `cpuManagerPolicy: static`, `topologyManagerPolicy`
values (`none`, `best-effort`, `restricted`, `single-numa-node`)
(https://kubernetes.io/docs/tasks/administer-cluster/topology-manager/); the reason codes
`Resources`, `Priority`, `ReqNodeNotAvail`, `Dependency`, `QOSMaxJobsPerUserLimit`.

Not verified (kept): `sinfo`/`squeue`/`sacct`/`sprio`/`seff` option strings, `cgroup.conf` keys,
`reservedSystemCPUs`, `memoryManagerPolicy: Static`, Volcano, JobSet, Kubeflow operators, Multus
annotation, Karpenter. Read-through with spot checks.

## assets/

| # | File | Was | Now | Source |
|---|---|---|---|---|
| 1 | `optimization-report-template.md` | `scripts/latency_stats.py --compare baseline.txt candidate.txt` (this makes the candidate the baseline: `--compare` takes the *second* file) | `scripts/latency_stats.py baseline.txt --compare candidate.txt` | the script's argument parser; exercised |
| 2 | `optimization-report-template.md` | `perf stat -M TopdownL2` as the only perf form | adds `-M PipelineL2` for AMD Zen | perf metric files (see profiling section) |
| 3 | `latency-budget-template.md` | "the per-call p99 has become the p50 of the parent" | "most parent requests now wait for a call slower than its p99" | 0.99^100 = 36.6% clear it |
| 4 | `latency-budget-template.md` | Mitigation column listed machine-wide settings with no owner; `cpupower idle-set -D 0`; "the single most common cause" | A sentence that the machine's owner decides and applies them; `-D <µs>`; "a frequent cause" | kit safety rules; cpupower man page |
| 5 | `perf-review-checklist.md` | "padding is 64 B (128 B where the adjacent-line prefetcher or the platform's destructive interference size demands it)" | "the cache-line size of the deployment targets (64 B on x86-64; larger where the platform requires it)" | consistency with `memory-and-cache.md` §4 |

Checked and found correct: the fan-out table in the budget template (0.99^10 = 90.4%,
0.99^100 = 36.6%); the per-call percentile rule p(1 - target_miss/N); the queueing allowance text;
the option names quoted in the checklist (`--correct-co --interval`, `--compare`).

---

## Compile and run totals

| What | Where | Result |
|---|---|---|
| C++ blocks in my files: 12 compilable as published (lock-free 3, simd 3, dual-language 2, memory 2, os 2); the SPSC ring, seqlock and the others were also built into test programs with a `main` | GCC 16.2 and Clang 23.1 for all; MSVC 19.51 for the 5 that use only the standard library and no GNU extension (CAS push, SPSC ring, seqlock, struct sizes, `Counter`) | all compile without warnings (`/wd4324` needed on MSVC for the over-aligned types); the two C++26 `<simd>` blocks compile on GCC 16.2 only, by design |
| Programs run | GCC 16.2 and Clang 23.1 | SPSC ring (two threads, 100,000 items), seqlock (writer and reader, 200,000 iterations), CAS push, C++26 `scale`/`dot`, TS-v2 `scale`/`dot` (kept only as a cross-check), Highway `ScaleImpl`, `axpy`/PMR/`Counter`, affinity and `mmap`: all exit 0 |
| ThreadSanitizer | Clang 23.1 `-fsanitize=thread` | SPSC ring and seqlock: no report |
| C block (NUMA first touch) | GCC 16.2 and Clang 23.1, `-std=c17 -fopenmp` | compiles without warnings |
| Rust blocks: 15 in my files | Rust Playground, stable 1.100 (nightly for `portable_simd`), edition 2024 | 11 compile as published (1 on nightly; in the loom block only the non-loom half is exercised, because the Playground has no `loom`); 4 could not be compiled there and say so next to the code or in this log: the `mimalloc`/`bumpalo::collections` function, the two-line `mimalloc` and `bumpalo` fragments in `memory-and-cache.md`, and the `core_affinity` line |
| Miri | Playground | the lock-free `push` example: clean |
| Python scripts | Compiler Explorer, Python 3.12 (smoke test on 3.8) | unit checks against hand-computed values and end-to-end runs pass for all four |
| `perf_triage.sh` | Git Bash here, `bash -n` and a run against a canned-output stand-in for `perf` | passes; not run against a real `perf` |
| Blocks not compiled | | the MPI API sketch, the two fragments in `memory-and-cache.md` marked as fragments, all YAML manifests, all shell command blocks |

## What "unconfirmed" still stands in the published text

1. AVX10.2 and APX availability per product (SKILL.md, simd file, architecture file): stated as
   "announced", with "check the shipping part".
2. The server-CPU table in `computer-architecture.md` §9: carries its own caveat.
3. The eight machine presets in `scripts/roofline.py`: labelled illustrative in the code and in the
   output.
4. `perf_triage.sh` handling of `:u` modifiers, hybrid PMU names and `cpu-clock`: tested with canned
   input only.
5. The DRA manifest and the other YAML fragments: checked against the documentation, not applied to
   a cluster.
6. `core_affinity::set_for_current` returning `bool`; kernel versions for EEVDF (6.6) and
   `sched_ext` (6.12); NVLink 5 "1.8 TB/s as stated by NVIDIA"; `UCX_RNDV_THRESH`; the CUDA
   block-size guidance and the Volkov citation: from memory, not re-fetched.
7. The order-of-magnitude table in SKILL.md: by its nature not sourced; labelled as illustration.

## Depth of review, honestly

Full claim-by-claim check, with sources or tests for the high-risk items: `SKILL.md`,
`references/lock-free-and-memory-model.md`, `references/simd-and-vectorization.md`,
`references/latency-budgets-and-tails.md` (all arithmetic recomputed), the five scripts (every
formula re-derived; the four Python scripts executed remotely), `assets/*.md`.

Line-by-line read with the main interfaces verified against primary sources, but with a list of
unverified items left in the "Not verified (kept)" paragraphs: `references/os-and-kernel-tuning.md`
(kernel parameters, cgroup v2, THP, sysctl, chrt, ethtool, cpupower, io_uring verified; the rest
not), `references/dual-language-idioms.md` (Rust side verified against the Rust documentation and
by compilation; the library name tables not), `references/memory-and-cache.md`,
`references/profiling-methodology.md`, `references/computer-architecture.md` (no sources exist for
most of its numbers, so the correction was to relabel and coarsen them, not to verify them).

Read-through with spot checks only: `references/gpu-and-accelerators.md`,
`references/parallel-and-distributed-hpc.md`, `references/schedulers-and-clusters.md`. In these
three, tool options and product descriptions that were neither verified nor changed remain, and
they are listed per file above.

## For the maintainer to decide

1. `SKILL.md` is 371 lines after the added safety section and the kit pointers (it was 351); the
   brief asks for about 350.
2. The header line `license: Proprietary` in `SKILL.md`.
3. Whether the server-CPU table (`computer-architecture.md` §9) and the `MACHINES` presets in
   `roofline.py` should stay at all, since they age quickly and cannot be sourced from primary
   documents.
4. Whether the three files that only got a spot-checked read (GPU, distributed HPC, schedulers)
   should get a dedicated claim-by-claim pass with access to a GPU node, an MPI installation and a
   test cluster; that is what verifying them properly needs.
5. The seqlock example now uses atomic words. If the maintainer prefers to show the common
   plain-payload form, it has to be shown as a deliberate step outside the language rules.

---

# Round 3 (2026-11-26)

Purpose: close every open item of the sections "What 'unconfirmed' still stands", "Depth of review,
honestly", "For the maintainer to decide" and each "Not verified (kept)" paragraph above. Sources
were fetched on 2026-11-26. Where a statement could not be confirmed it was removed or reworded to
what the source says; nothing is carried forward as "unconfirmed". This section was appended file
by file as each file was finished.

Compile services: Compiler Explorer, GCC 16.2 (`g162`) and Clang 23.1 (`clang2310`),
`-Wall -Wextra -Wpedantic -Werror`. Compiler Explorer offers no MPI library (`#include <mpi.h>`:
"No such file or directory" on GCC 16.2) and no `<numa.h>`.

## Round 3: items from memory (point 6 of the "unconfirmed" list)

| Item | Result | Source |
|---|---|---|
| `core_affinity::set_for_current` returns `bool` | Confirmed: `pub fn set_for_current(core_id: CoreId) -> bool` (0.8.3) | https://docs.rs/core_affinity/latest/core_affinity/fn.set_for_current.html |
| EEVDF in Linux 6.6 | Confirmed: "The Linux kernel began transitioning to EEVDF in version 6.6"; the 6.6 release notes say it replaces CFS; 6.12 completes the transition | https://docs.kernel.org/scheduler/sched-eevdf.html ; https://kernelnewbies.org/Linux_6.6 ; https://kernelnewbies.org/Linux_6.12 |
| `sched_ext` in Linux 6.12 | Confirmed: 6.12 "includes the first pieces of sched_ext" | https://kernelnewbies.org/Linux_6.12 ; https://docs.kernel.org/scheduler/sched-ext.html |
| NVLink 5 "1.8 TB/s per GPU" | Confirmed, and extended: NVIDIA's table gives 900 GB/s (4th generation), 1,800 GB/s (5th), 3,000 GB/s (6th) per GPU | https://www.nvidia.com/en-us/data-center/nvlink/ (specifications table) |
| `UCX_RNDV_THRESH` | Confirmed: configuration key `RNDV_THRESH`, default `auto`, "Threshold for switching from eager to rendezvous protocol", with `intra` and `inter` sub-keys; `ucx_info -c` prints all variables | https://github.com/openucx/ucx/blob/master/src/ucp/core/ucp_context.c ; https://openucx.readthedocs.io/en/master/faq.html |
| CUDA block-size guidance | Confirmed: multiple of the warp size, at least 64, "Between 128 and 256 threads per block is a good initial range" | CUDA C++ Best Practices Guide, "Thread and Block Heuristics", https://docs.nvidia.com/cuda/cuda-c-best-practices-guide/ |
| Volkov citation | Confirmed and completed: V. Volkov (UC Berkeley), "Better Performance at Lower Occupancy", 22 September 2010 | https://www.nvidia.com/content/GTC-2010/pdfs/2238_GTC2010.pdf |
| AVX10.2 and 256-bit | Confirmed from Intel's own document: revision 4.0 (8 May 2025) removed the AVX10/256-specific features; "AVX10/512 will be used in all Intel products, supporting vector lengths of 128, 256, and 512 in all product lines" | Intel AVX10.2 Architecture Specification, 361050-007US, revision 7.0, April 2026 (https://cdrdv2.intel.com/v1/dl/getContent/828965) |
| AVX10.2 / APX per product | The GCC manual's `-march=novalake` and `-march=diamondrapids` enable AVX10.2 and APX_F. No Intel product page for a shipping part with AVX10.2 was found, so the text names no product and says to read the part's specification page | https://gcc.gnu.org/onlinedocs/gcc/x86-Options.html |

## Round 3: scripts/perf_triage.sh

Checked against the "CSV FORMAT" and "INTEL HYBRID SUPPORT" sections of perf-stat(1)
(https://man7.org/linux/man-pages/man1/perf-stat.1.html), perf-list(1) (event modifiers) and
perf's source (`tools/perf/util/evsel.c`, `tools/perf/util/stat-display.c`, kernel master).

| # | Was | Now | Source |
|---|---|---|---|
| 1 | `perf stat -x,` | `LC_ALL=C perf stat -x ';'`, awk splits on `;` | man page: commas in the output are not quoted and a different separator is recommended |
| 2 | Field positions assumed (value, unit, name) | Confirmed for the options the script uses (no `-I`, no per-CPU aggregation): `print_counter_value_csv` prints value, unit (always, possibly empty), event name; extra metric lines have empty leading fields and are skipped | man page field list; `stat-display.c` |
| 3 | A hybrid name with a modifier (`cpu_core/cycles/u`) lost its modifier, so the run was not flagged as restricted; any modifier (also `:H`) was treated as "restricted to user space" | The modifier is taken after the colon or after the last slash; only a modifier with `u` and without `k` marks the run as user-only | `evsel__fallback`: on `EACCES` with `perf_event_paranoid > 1` perf renames the event to `name:u`, or `name` + `u` when the name already contains `/`; a separate fallback appends `H` (exclude guest) |
| 4 | Not-counted test matched any text containing `<not` | Matches the two exact strings `<not counted>` and `<not supported>`; a value must be a plain number | `stat-display.c` (`CNTR_NOT_COUNTED`, `CNTR_NOT_SUPPORTED`) |
| 5 | Frequency derived from `task-clock` whatever its unit | Only when the unit field is `msec` | CSV unit field |
| 6 | Counter listing printed the folded name | Prints the name as perf reported it; folding is used only for the derived metrics | reading |

Exercised under Git Bash with a stand-in for `perf` printing `;`-separated lines in three shapes
(plain; hybrid with `/u`; `:H` plus a hybrid name without modifier): IPC 0.500 / 1.500 / 2.000 and
2.999 GHz as computed by hand; the hybrid run prints the "restricted to user space" line and no
frequency; the `:H` run prints a frequency and no restriction line. **Impossible without
hardware:** a run against a real Linux PMU. The script's header says so. The statement in the
round-2 log that perf reports `cpu-clock` with `-C` could not be confirmed from documentation; the
script accepts either clock name, so nothing depends on it.

`scripts/latency_stats.py`: the phrase "assumption-free" is no longer in the file (checked with a
search over the whole skill); the `bootstrap_ci` docstring states the independence assumption. No
change was needed in this round.

## Round 3: references/lock-free-and-memory-model.md (seqlock decision)

The atomic-words version stays as the correct example. Added a labelled subsection "Note: the
common plain-payload form is outside the C++ rules" with: why it is a data race, that fences order
atomic accesses only, the WG21 proposal for the missing facility, what the kernel does, and the
conditions for keeping the form as a documented exception.

| Statement | Source |
|---|---|
| Definition of a data race and that it is undefined behaviour | https://eel.is/c++draft/intro.races |
| The seqlock reader's plain copy races; `atomic_load_per_byte_memcpy` proposed; target Concurrency TS 2 | P1478R8, H.-J. Boehm, "Byte-wise atomic memcpy", https://www.open-std.org/jtc1/sc22/wg21/docs/papers/2022/p1478r8.html |
| The facility is not in the draft's `<atomic>` | https://eel.is/c++draft/atomics.syn (no `per_byte` name in the synopsis) |
| Kernel readers copy data inside the read section and retry; not usable with pointers | https://docs.kernel.org/locking/seqlock.html |
| `seqlock.h` marks the read section for the kernel's race detector (`kcsan_atomic_next`, `kcsan_nestable_atomic_begin`) | https://github.com/torvalds/linux/blob/master/include/linux/seqlock.h |
| The kernel is GNU C with `-fno-strict-aliasing` and has its own memory model | kernel `Makefile` (`-std=gnu11`, `KBUILD_CFLAGS += -fno-strict-aliasing`); https://docs.kernel.org/dev-tools/kcsan.html (refers to the LKMM) |

## Round 3: references/gpu-and-accelerators.md (full claim-by-claim pass)

Sources: CUDA Programming Guide 13.5 (https://docs.nvidia.com/cuda/cuda-programming-guide/), CUDA
C++ Best Practices Guide, nvcc manual (https://docs.nvidia.com/cuda/cuda-compiler-driver-nvcc/),
Nsight Compute Profiling Guide and CLI manual, Nsight Systems User Guide, NCCL environment
variables, nccl-tests README, nvidia-smi manual, NVIDIA product pages (A100, H100, NVLink, Grace),
ROCm documentation, project READMEs.

| # | Was | Now | Source |
|---|---|---|---|
| 1 | "wavefronts (64, AMD)" | Width removed | no AMD source reachable (amd.com timed out on every attempt) |
| 2 | `-maxrregcount`; block-size advice | `nvcc --maxrregcount`; Best Practices Guide wording (multiple of 32, 128 to 256 to start, at least 64) | nvcc manual 4.2.7.6; Best Practices Guide 11.3 |
| 3 | Stall names `Stall Long Scoreboard`, `Stall MIO Throttle`; "Memory Throughput"/"Compute Throughput" | The documented section ("GPU Speed Of Light Throughput") and the documented meaning of the long-scoreboard and MIO-throttle stall reasons | Nsight Compute Profiling Guide (`smsp__pcsamp_warps_issue_stalled_long_scoreboard`, `..._mio_throttle`) |
| 4 | "32 banks, 4 bytes wide" (not re-fetched in round 2) | Confirmed: "Shared memory has 32 banks that are organized such that successive 32-bit words map to successive banks" | CUDA Programming Guide 13.5, 2.3.4.2 |
| 5 | Coalescing: "32/64/128-byte transactions", "1-4 transactions", "8-32x waste" | Figures removed; the documented fact (minimum transaction larger than most word sizes; requested versus actual throughput) | Best Practices Guide 9.2, 10.2.1 |
| 6 | "`const` with `__restrict__`" | `__restrict__` on pointer parameters, supported by nvcc | CUDA Programming Guide 5.4.1.4 |
| 7 | "memory bandwidth (multiple TB/s per the data sheets)" | 2,039 GB/s (A100 80GB SXM), 3.35 TB/s (H100 SXM) | https://www.nvidia.com/en-us/data-center/a100/ ; https://www.nvidia.com/en-us/data-center/h100/ |
| 8 | `ncu --set roofline` | Not found in the CLI manual; replaced by the documented section name `SpeedOfLight_RooflineChart` with `--section`, and `ncu --list-sets` | Nsight Compute CLI manual (`--set full`, `--list-sets`, `--section`, `-k` regex filter) |
| 9 | Launch overhead "microseconds"; default-stream description | No figure; legacy default stream "per context, implicitly synchronizes with other streams", `per-thread` does not | CUDA Programming Guide 4.2 (CUDA Graphs); nvcc manual 4.2.6.1 |
| 10 | `cudaHostAlloc` or `cudaMallocHost` | Confirmed; `cudaHostAlloc` "defaults to the same behavior as cudaMallocHost, but also takes flags"; `cudaFreeHost` | CUDA Programming Guide, page-locked host memory |
| 11 | "matrix cores on AMD"; "far more throughput" | AMD part removed (no source reachable); H100 figures given (34 TFLOP/s fp64, 67 TFLOP/s fp64 tensor core) | H100 page |
| 12 | bf16 "same exponent range as fp32, no loss scaling required"; TF32 "one-line switch" | bf16: 8 exponent bits, 8 bits of precision; TF32: 10-bit mantissa, 8-bit exponent, may be on by default in libraries | https://en.cppreference.com/w/cpp/types/floating-point (`std::bfloat16_t`); NVIDIA blog "TensorFloat-32 in the A100 GPU" and the TensorRT accuracy page (found by search; the blog page itself was not retrievable as text) |
| 13 | NVLink and UALink rows | NVLink per generation from NVIDIA's table; UALink 200G 1.0: 200 Gb/s per lane, up to 1,024 accelerators. The "4 lanes per port", the dates and "no shipping products" were not on the consortium's page: removed | https://www.nvidia.com/en-us/data-center/nvlink/ ; https://ualinkconsortium.org/specification/ |
| 14 | `all_reduce_perf -b 8 -e 8G -f 2 -g 8`; `NCCL_ALGO` | Confirmed (`./build/all_reduce_perf`, same options in the README); `NCCL_ALGO` since NCCL 2.5, comma-separated list | https://github.com/NVIDIA/nccl-tests ; https://docs.nvidia.com/deeplearning/nccl/user-guide/docs/env.html |
| 15 | `nvidia-smi topo -m` | Confirmed (used five times in the manual) | https://docs.nvidia.com/deploy/nvidia-smi/ |
| 16 | "Gradient bucketing in DDP/FSDP" | Framework names removed (the PyTorch page was not retrievable) | - |
| 17 | HIPIFY, SYCL "Codeplay plugins", Kokkos/RAJA | `hipify-clang`, `hipify-perl`; SYCL 2020 with OpenCL and CUDA backends (the Codeplay page was unreachable: removed); Kokkos backends from its README | https://rocm.docs.amd.com/projects/HIPIFY/ ; https://www.khronos.org/sycl/ ; https://github.com/kokkos/kokkos ; https://github.com/LLNL/RAJA |
| 18 | `nvc++ -stdpar=gpu` | Confirmed | NVIDIA HPC SDK C++ parallel algorithms documentation (archive 23.x, found by search) |
| 19 | El Capitan (AMD), Aurora (Intel) | Confirmed: AMD Instinct MI300A; Intel Data Center GPU Max | https://top500.org/lists/top500/2026/11/ |
| 20 | Rust crates | `cudarc` (safe, `Result` and sys layers; driver, NVRTC, cuBLAS, cuDNN, NCCL and others), `cust` ("wrapper around the CUDA Driver API"), Rust CUDA and `rust-gpu` (both READMEs: early stage, not production-ready), `wgpu` (WebGPU-based; Vulkan, Metal, D3D12, OpenGL) | docs.rs pages and project READMEs |
| 21 | ROCm profilers "formerly Omniperf", "formerly Omnitrace"; "VTune with GPU analysis + Advisor" | rocprofv3 (ROCprofiler-SDK), ROCm Compute Profiler, ROCm Systems Profiler ("successor to ROCm/omnitrace"); VTune GPU Offload analysis. "formerly Omniperf" and Advisor were not confirmed: removed | https://rocm.docs.amd.com/projects/rocprofiler-sdk/ , `/rocprofiler-systems/` , `/rocprofiler-compute/` ; Intel VTune user guide |

Also confirmed without change: warps of 32 and warp divergence, `__launch_bounds__`,
`cudaOccupancyMaxActiveBlocksPerMultiprocessor`, `cudaMemAdvise`, `cudaMemPrefetchAsync`,
`cudaMemcpyAsync`, GPUDirect RDMA and GPUDirect Storage (documentation exists under those names),
`nsys --trace` values and `--mpi-impl openmpi|mpich`, `ncu --set full -k`. PCIe raw rates are
arithmetic on the link rate and the 128b/130b encoding. **Impossible without hardware:** building
or running any CUDA code; the file says so in its first paragraph.

## Round 3: references/parallel-and-distributed-hpc.md (full claim-by-claim pass)

| # | Was | Now | Source |
|---|---|---|---|
| 1 | OpenMP variable values "not verified" | Confirmed and documented in the text: `OMP_PROC_BIND` (`true`, `false`, list of `primary`, `close`, `spread`; `master` deprecated since 5.1), `OMP_PLACES` (`threads`, `cores`, `sockets`, `ll_caches`, `numa_domains`, or a list), `OMP_WAIT_POLICY` (`active`, `passive`) | https://gcc.gnu.org/onlinedocs/libgomp/ (OMP_PROC_BIND, OMP_PLACES, OMP_WAIT_POLICY) |
| 2 | No OpenMP code | New example `sum_squares` (`parallel for schedule(static) reduction`) | compiled and run with `-std=c++20 -O2 -fopenmp` on GCC 16.2 and Clang 23.1: exit 0, exact result; without `-fopenmp` GCC reports the ignored pragma under `-Wall -Werror`, which the text states |
| 3 | MPI "API sketch" with elided arguments | A complete function `exchange_halo` (non-blocking halo exchange) plus a list of the four communication styles | signatures from the MPI 4.1 standard (https://www.mpi-forum.org/docs/mpi-4.1/mpi41-report.pdf: `MPI_Isend`, `MPI_Irecv`, `MPI_Waitall`, `MPI_Send_init`, `MPI_Recv_init`, `MPI_Start`, `MPI_Wait`, `MPI_Win_create`, `MPI_Put`, `MPI_Get`, `MPI_Win_flush`, `MPI_PROC_NULL`, `MPI_REQUEST_NULL`, `MPI_STATUSES_IGNORE`, `MPI_ERRORS_ARE_FATAL` as default handler). **Not compiled against MPI**: Compiler Explorer has none. Compiled on GCC 16.2 and Clang 23.1 against a declaration-only stub of those bindings (syntax and types only), as the file states |
| 4 | "Intel TBB"; "composes across libraries" | oneTBB (oneAPI Threading Building Blocks); work stealing confirmed | https://github.com/uxlfoundation/oneTBB ; oneTBB guide "How Task Scheduler Works" |
| 5 | stdexec "reference implementation" | Confirmed | https://github.com/NVIDIA/stdexec (README) |
| 6 | Thread levels | Wording of the standard: FUNNELED is "only the main thread"; the values are monotonic | MPI 4.1, section on `MPI_Init_thread`; Open MPI man page |
| 7 | Collectives cost table with O() claims and algorithm claims | Table rewritten to what follows from each operation's definition; algorithm claims removed | definitions in MPI 4.1 |
| 8 | "`MPICH_*`, `OMPI_MCA_coll_*`, `UCX_*`, `FI_LOG_LEVEL`" | `OMPI_MCA_<parameter>` (documented), `UCX_LOG_LEVEL` (documented values fatal to poll), `FI_LOG_LEVEL` (documented); the MPICH prefix was not confirmed (mpich.org refused the fetch): replaced by "list the control variables of your build" | https://docs.open-mpi.org/en/main/mca.html ; UCX `global_opts.c` ; https://ofiwg.github.io/libfabric/main/man/fabric.7.html |
| 9 | OSU benchmark names | Confirmed: `osu_latency`, `osu_bw`, `osu_allreduce` | https://mvapich.cse.ohio-state.edu/benchmarks/ |
| 10 | GPU-aware MPI "fallback is silent and slow" | The Open MPI check command | https://docs.open-mpi.org/en/main/tuning-apps/accelerators/cuda.html |
| 11 | RDMA "a few microseconds within a rack"; "RoCE ... collapses under congestion" | Both removed; neutral statement | unsourced |
| 12 | Diagnostics | Confirmed: `ibstat`, `ibv_devinfo` (man pages), `ib_write_bw`, `ib_write_lat`, `ib_read_bw`, `ib_read_lat` (perftest README), `ucx_info -d`, `fi_info` | man7.org; https://github.com/linux-rdma/perftest ; UCX FAQ; https://ofiwg.github.io/libfabric/main/man/fi_info.1.html |
| 13 | Interconnect table: "dragonfly topology", "adaptive routing", "NVIDIA Quantum", "SHARP", UEC feature list, EFA "out-of-order delivery and multipath", UALink dates | Reduced to what the sources state: Slingshot-11 on El Capitan, Frontier, Aurora; UEC Specification 1.0 on 11 June 2025 (1.1 since); EFA: OS bypass through SRD, used through libfabric; NVLink per generation; UALink 200G 1.0 | https://top500.org/lists/top500/2026/11/ ; https://ultraethernet.org/ (press release of 11 June 2025) ; https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/efa.html ; NVIDIA and UALink pages as above |
| 14 | `lfs setstripe -c 8 -S 4M dir` | Confirmed (`-c` stripe count, `-S` stripe size in the manual's examples) | https://doc.lustre.org/lustre_manual.xhtml (section 19.3) |
| 15 | "GPFS/Spectrum Scale" | "IBM Storage Scale (GPFS)" | https://www.ibm.com/docs/en/storage-scale |
| 16 | Young/Daly without citation; "At 10,000 nodes, something fails during every long job" | Citations added; sentence softened | Crossref records: Young, CACM 17(9), 1974, doi 10.1145/361147.361115; Daly, FGCS 22(3), 2006, doi 10.1016/j.future.2004.11.016 |
| 17 | SCR, VeloC | SCR and VELOC (spelling of the project), both described from their READMEs | https://github.com/LLNL/scr ; https://github.com/ECP-VeloC/VELOC |
| 18 | "NVL72 ... dozens of GPUs" | 72 GPUs | NVIDIA NVLink page |

Existence and one-line role confirmed from the projects' own pages: mpiP (LLNL, "light-weight MPI
profiler"), Score-P, METIS, ParMETIS, Zoltan, HDF5, ADIOS2, netCDF, hwloc, Caliper, Darshan
("lightweight I/O characterization tool"), IOR and mdtest. MPI 5.0 was approved on 5 June 2025
(https://www.mpi-forum.org/docs/). Compile summary: 1 C++ block compiled and run on GCC 16.2 and
Clang 23.1; 1 C++ block compiled against a stub only; 1 Rust block unchanged from round 2.
**Impossible without hardware:** running the MPI example and any fabric benchmark.

## Round 3: references/schedulers-and-clusters.md (full claim-by-claim pass)

Sources: Slurm 26.11 manual pages (sinfo, squeue, sacct, sprio, scontrol, sbatch, srun,
cgroup.conf, topology.conf, sched_config, heterogeneous_jobs, overview) on slurm.schedmd.com;
kubernetes.io; kueue.sigs.k8s.io; keda.sh; NVIDIA GPU Operator and MPS documentation; READMEs.

| # | Was | Now | Source |
|---|---|---|---|
| 1 | "Slurm is the most widely used workload manager on large HPC systems" | The project's own description | https://slurm.schedmd.com/overview.html |
| 2 | Option strings "not verified" | Confirmed: `sinfo -o` fields `%P %a %l %D %t %N`; `squeue --me --start`; `sacct --format` fields `JobID, Elapsed, MaxRSS, AveCPU, State, ExitCode, NodeList`; `sprio -j`; `scontrol requeue`; `--gpu-bind=closest` (= `--tres-bind=gres/gpu:closest`); `--hint=nomultithread`; `--exclusive`; `--mem-bind=local`; `--array`; heterogeneous `:` syntax; `--signal=[{R|B}:]<sig>[@time]` | the manual pages named above |
| 3 | `scontrol show node <n>` piped to a grep for `CfgTRES`, `AllocTRES`, `State` | The grep pattern removed (output field names are not in the manual) | scontrol manual |
| 4 | `seff` | Kept, described as a contributed script not installed everywhere | https://github.com/SchedMD/slurm/tree/master/contribs/seff |
| 5 | `cgroup.conf` keys | Confirmed: `ConstrainCores`, `ConstrainDevices`, `ConstrainRAMSpace` (`=yes`) | https://slurm.schedmd.com/cgroup.conf.html |
| 6 | "on dragonfly machines ..."; backfill claims with superlatives | `topology.conf` with `SwitchName` lines; backfill described as in the scheduling guide | https://slurm.schedmd.com/topology.conf.html ; https://slurm.schedmd.com/sched_config.html |
| 7 | `srun --accel-bind` (removed in round 2) | Not present in the 26.11 srun page: stays out | https://slurm.schedmd.com/srun.html |
| 8 | slurm-bridge description | "Run Slurm as a Kubernetes scheduler" | https://github.com/SlinkyProject/slurm-bridge |
| 9 | `reservedSystemCPUs`, `memoryManagerPolicy: Static` "not verified" | Confirmed; the Static policy also needs `reservedMemory` | https://kubernetes.io/docs/tasks/administer-cluster/reserve-compute-resources/ ; `/memory-manager/` |
| 10 | DRA CEL `compareTo(...) >= 0` "not tested" | Confirmed as a documented CEL quantity function (with `isGreaterThan`, `isLessThan`) | https://kubernetes.io/docs/reference/using-api/cel/ |
| 11 | MIG "separate SM and memory slices"; MPS; time-slicing | MIG: memory and fault isolation; time-slicing "trades the memory and fault-isolation that is provided by MIG"; MPS: kernels of several processes run concurrently | https://docs.nvidia.com/datacenter/cloud-native/gpu-operator/latest/gpu-sharing.html ; https://docs.nvidia.com/deploy/mps/when-to-use-mps.html |
| 12 | Kueue, Volcano, KAI, JobSet, Kubeflow rows | Each from its own documentation; "Kubeflow Training Operator" is now Kubeflow Trainer with `TrainJob` (Training Operator V1 is legacy); Volcano is a CNCF incubating project | https://kueue.sigs.k8s.io/docs/overview/ ; READMEs of volcano-sh/volcano, kubernetes-sigs/jobset, KAI-Scheduler, kubeflow/trainer, kubeflow/mpi-operator |
| 13 | Multus annotation | Confirmed: `k8s.v1.cni.cncf.io/networks` | https://github.com/k8snetworkplumbingwg/multus-cni (quickstart) |
| 14 | "scales to zero, which the HPA does not do by default" | **Outdated**: the HPA scales to zero on object and external metrics, `HPAScaleToZero` beta and on by default since Kubernetes 1.37; never on resource metrics | https://kubernetes.io/docs/tasks/run-application/horizontal-pod-autoscale/ |
| 15 | KEDA trigger metadata "not re-fetched" | Confirmed: prometheus (`serverAddress`, `query`, `threshold`), kafka (`bootstrapServers`, `consumerGroup`, `topic`, `lagThreshold`), aws-sqs-queue (`queueURL`, `queueLength` default 5, `awsRegion`) | https://keda.sh/docs/latest/scalers/ (prometheus, apache-kafka, aws-sqs) |
| 16 | "60-70%", "95%" utilization figures; cold start "minutes"; "pause-pod trick" | Removed | unsourced |

Cluster Autoscaler, Karpenter and the DCGM exporter exist under those names (project pages).
**Impossible without hardware:** applying the manifests to an API server; the file says to use a
server-side dry run.

## Round 3: references/os-and-kernel-tuning.md (pass finished)

Sources: docs.kernel.org (intel_pstate, cpufreq, cpuidle, sysctl/kernel, sysctl/vm, no_hz,
sched-stats, hugetlbpage, transhuge, msg_zerocopy, af_xdp, vfio), the kernel's
`Documentation/admin-guide/kernel-parameters.txt` and `Documentation/ABI/testing/sysfs-devices-system-cpu`,
man7.org (sched(7), socket(7), tcp(7), ip(7), vdso(7), clock_gettime(2), mallopt(3), mmap(2),
madvise(2), mlockall(2), recvmmsg(2), taskset(1), numactl(8), numastat(8), lscpu(1), perf-sched(1),
perf-bench(1)), the turbostat and cpupower man pages in the kernel tree, jemalloc(3), the bcc,
bpftrace, TuneD, liburing, OpenOnload and DPDK documentation, docs.rs.

| # | Was | Now | Source |
|---|---|---|---|
| 1 | "The jitter ladder": causes placed in bands from 100 ns to ms, without a source | A table of causes and the observation that confirms each; no durations. `perf bench sched pipe`, `perf bench syscall basic` and `perf bench futex wake` named as the way to put numbers on the target | perf-bench(1) (suites `sched pipe`, `syscall basic`, `futex wake`) |
| 2 | "Durations in this file are order-of-magnitude illustrations" | The file gives no durations; vDSO "tens of nanoseconds", syscall "on the order of 100 ns", "single-digit-microsecond", "a few µs within a rack" removed | BRIEF2: numbers need a source |
| 3 | `intel_pstate/no_turbo`, cpufreq `boost` "not verified" | Confirmed: `no_turbo` "If set (equal to 1), the driver is not allowed to set any turbo P-states", default 0; the `boost` file under `/sys/devices/system/cpu/cpufreq/` "is not present if the underlying scaling driver does not support" boosting | https://docs.kernel.org/admin-guide/pm/intel_pstate.html ; `/cpufreq.html` |
| 4 | `kernel.numa_balancing`, `vm.zone_reclaim_mode` | Confirmed, comments reworded to the documented meaning | https://docs.kernel.org/admin-guide/sysctl/kernel.html ; `/vm.html` |
| 5 | Boot parameters `intel_pstate=disable`, `processor.max_cstate`, `idle=poll`, hugepage parameters | Confirmed; `intel_idle.max_cstate` added | `kernel-parameters.txt` |
| 6 | `/sys/devices/system/cpu/isolated`, `nohz_full` "not re-fetched" | Confirmed (read-only lists) | `Documentation/ABI/testing/sysfs-devices-system-cpu` |
| 7 | `MALLOC_TRIM_THRESHOLD_`, jemalloc `retain` / `muzzy_decay_ms` "not verified" | Confirmed and explained: `M_TRIM_THRESHOLD` default 128*1024, -1 disables trimming; `opt.retain`, `opt.dirty_decay_ms`, `opt.muzzy_decay_ms` | mallopt(3); https://jemalloc.net/jemalloc.3.html |
| 8 | `SO_BUSY_POLL`, `MSG_ZEROCOPY`, "avoid TCP_NODELAY surprises" | A table of socket options with documented meaning: `TCP_NODELAY`, `TCP_QUICKACK` (not permanent), `SO_BUSY_POLL` (3.11, `CAP_NET_ADMIN` to raise), `SO_REUSEPORT` (3.9), `SO_TIMESTAMPNS`, `MSG_ZEROCOPY` (TCP, UDP, VSOCK; "generally only effective at writes over around 10 KB"), `IP_ADD_MEMBERSHIP`, `recvmmsg`/`sendmmsg` | tcp(7), socket(7), ip(7), recvmmsg(2); https://docs.kernel.org/networking/msg_zerocopy.html |
| 9 | bcc names with `-bpfcc` | Confirmed as Debian/Ubuntu packaging; the tools are `runqlat`, `offcputime` and so on | https://github.com/iovisor/bcc (README, INSTALL.md) |
| 10 | bpftrace one-liner with `args->prev_pid` and `printf("%s\n", kstack)` | `args.prev_pid` and `print(kstack)`, the syntax of the current manual | https://github.com/bpftrace/bpftrace/blob/master/docs/language.md |
| 11 | DPDK, Onload, AF_XDP, VFIO descriptions | Reworded to each project's own description; "near-DPDK latency", "lowest latency and highest packet rates", VPP/F-Stack/TLDK removed | https://doc.dpdk.org/guides/prog_guide/overview.html ; https://github.com/Xilinx-CNS/onload ; https://docs.kernel.org/networking/af_xdp.html ; https://docs.kernel.org/driver-api/vfio.html |
| 12 | Rust io_uring crates | Confirmed: `tokio-uring` 0.5, `io-uring`, `glommio` ("thread per core"), `monoio` ("thread-per-core Rust runtime with io_uring/epoll/kqueue"); the claim about which gives better tails removed | docs.rs |
| 13 | TuneD profile names "not re-fetched" | Confirmed: `latency-performance` and `realtime` are in the project's `profiles` directory | https://github.com/redhat-performance/tuned |
| 14 | `rdtsc` / `rdtscp` serialization | Confirmed and made exact: neither is serializing; `lfence; rdtsc`; `rdtscp` waits until all previous instructions have executed | Intel SDM text as mirrored at https://www.felixcloutier.com/x86/rdtsc and `/rdtscp` |
| 15 | `CLOCK_MONOTONIC_COARSE` "resolution of the timer tick (1 to 10 ms)" | The man page's wording (faster, less precise); read the resolution with `clock_getres` | clock_gettime(2) |
| 16 | `SCHED_BATCH` "less preemption, worse latency" | The man page's description | sched(7) |
| 17 | C++ examples | Brought in line with the kit's coding style: full names, braces, `[[nodiscard]]`, checked `mlockall` result, the `madvise` result explicitly discarded with the reason | `kit/.claude/rules/coding-style.md`, `error-handling.md`; both blocks compile on GCC 16.2 and Clang 23.1 (`-std=c++17 -Wall -Wextra -Wpedantic -Werror`) |

Also confirmed without change: `taskset -c`, `numactl --physcpubind/--membind/--cpunodebind/--interleave/--show/--hardware`,
`hwloc-bind core:8` form and `--get`, `lscpu -e`, `numastat -p`, `perf sched record` /
`perf sched latency --sort max`, `/proc/<pid>/schedstat` (time on CPU, time waiting, timeslices),
`turbostat --interval`, `cpupower frequency-set -g`, `MAP_POPULATE`, `MADV_HUGEPAGE`,
`mlockall(MCL_CURRENT | MCL_FUTURE)`, the hugetlbfs mount, the `current_clocksource` attribute
(kernel `kernel/time/clocksource.c`), the vDSO symbol `__vdso_clock_gettime` on x86-64.
**Impossible without hardware:** running any of the machine-wide commands (they are the user's to
run in any case).

## Round 3: references/profiling-methodology.md (pass finished)

| # | Was | Now | Source |
|---|---|---|---|
| 1 | `./toplev.py --level 2`, `--level 3 --no-multiplex` | `-l2`, `-l3 --no-multiplex` (`--level` is an option of another pmu-tools script) | https://github.com/andikleen/pmu-tools (README: `toplev -l2 program`) |
| 2 | FlameGraph script names, `--colors=io`, `difffolded.pl` "not verified" | Confirmed | https://github.com/brendangregg/FlameGraph |
| 3 | `cargo flamegraph --bin myapp` | `--bin=myapp` as in its README; `samply record ./app` added | https://github.com/flamegraph-rs/flamegraph ; https://github.com/mstange/samply |
| 4 | `offcputime-bpfcc -df` | Confirmed: `-d` delimiter between kernel and user stacks, `-f` folded output | bcc `tools/offcputime_example.txt` |
| 5 | `strace -c -f -p`, `perf trace -p`, `perf lock record/report` | Confirmed; `perf lock` described as kernel lock events, `perf lock contention` named; bpftrace `args.id` | strace(1), perf-trace(1), perf-lock(1) |
| 6 | "Bad Speculation > 10%", "Front-End Bound > 20%" | Thresholds removed ("dominant") | unsourced |
| 7 | VTune, Advisor rows | The analysis names of the current user guides | Intel VTune Profiler and Advisor user guides (intel.com/content/www/us/en/docs/) |
| 8 | LIKWID "x86"; `likwid-perfctr -C <cpus> -g MEM_DP -m` | Intel, AMD, ARMv8, POWER9; group names are per processor (`MEM_DP` exists for Skylake-X and not for Zen 4 or Sapphire Rapids in the repository's group directory), `-a` lists them, `-H -g` explains one; `likwid-bench -t stream -w S0:1GB:4` | https://github.com/RRZE-HPC/likwid (README, `groups/`, wiki pages Likwid-Bench and likwid-perfctr) |
| 9 | Hotspot, heaptrack, Valgrind tools, `dhat` crate | Confirmed (Hotspot "the Linux perf GUI"; `heaptrack <app>` and `heaptrack_gui`; Memcheck, Cachegrind, Callgrind, Helgrind, DRD, Massif, DHAT; `dhat::Alloc` as `#[global_allocator]` plus `dhat::Profiler::new_heap()`) | project READMEs; https://valgrind.org/docs/manual/manual-intro.html ; https://docs.rs/dhat |
| 10 | HPCToolkit, TAU, Caliper descriptions | From each project's page; "Adiak" and "SPOT" removed (not in Caliper's README) | https://hpctoolkit.org/ ; https://www.cs.uoregon.edu/research/tau/ ; https://github.com/LLNL/Caliper |
| 11 | No mention of LTTng, Tracy, Perfetto, Valgrind's thread checkers (Part III of the master guideline) | One row each in the tools table, overview only | https://lttng.org/ ; https://github.com/wolfpld/tracy ; https://github.com/google/perfetto |
| 12 | "AVX-512 license-based clock reduction" | "a lower clock under heavy vector load" | part-specific; no general source |

Confirmed without change: `perf stat -d` (L1 and LLC events; `-d -d` adds TLB events),
`perf record -g` / `--call-graph` (`fp`, `dwarf`), `perf c2c record` / `report` ("Shared Data
C2C/HITM Analyzer"), `perf mem record` / `report`, `perf stat --topdown`, `perf list metricgroup`,
precise-event modifiers `:p`/`:pp`, bcc tools `biolatency`, `runqlat`, `cachestat`, `tcpretrans`,
`funclatency`, bpftrace `profile:hz:rate`, `hist()`, `count()`, `ustack`, `pidstat` (sysstat).
Arm Streamline's page could not be retrieved as text (the site needs scripts); the row keeps only
the tool's name and vendor.

## Round 3: references/memory-and-cache.md (pass finished)

| # | Was | Now | Source |
|---|---|---|---|
| 1 | `pahole -C`, `-Zprint-type-sizes` | Confirmed (`-C, --class_name`; `print_type_sizes` is an unstable rustc option) | https://github.com/acmel/dwarves (man-pages/pahole.1); rustc `compiler/rustc_session/src/options.rs` |
| 2 | "an unaligned load inside one cache line costs about the same ... one that crosses costs more" | Intel's statement and its one published figure (page-split load penalty from 100 cycles to 5 with Skylake) | Intel Optimization Reference Manual 248966-051US (October 2026), sections 2.7 and 5 |
| 3 | `std::aligned_alloc` "which MSVC's library does not provide" | Confirmed, with the Microsoft alternative `_aligned_malloc` / `_aligned_free` | https://en.cppreference.com/w/cpp/memory/c/aligned_alloc |
| 4 | `CachePadded` "per-architecture alignment" | 128 bytes on x86-64, aarch64 and powerpc64, "a reasonable guess" | https://docs.rs/crossbeam-utils/latest/crossbeam_utils/struct.CachePadded.html |
| 5 | Allocator table and link names | tcmalloc (`-ltcmalloc`, gperftools README), jemalloc, mimalloc ("general purpose ... allocator built by Microsoft"; `-lmimalloc`), `mimalloc::MiMalloc`, `tikv_jemallocator::Jemalloc` confirmed | project READMEs; docs.rs |
| 6 | PMR fragment that did not compile alone | A complete function `total_price` using `std::pmr::null_memory_resource()` as upstream; pool resources named | compiled on GCC 16.2, Clang 23.1 and MSVC 19.51; run on GCC and Clang (exit 0); https://en.cppreference.com/w/cpp/memory/null_memory_resource ("allocate() function always throws std::bad_alloc") ; `/unsynchronized_pool_resource` |
| 7 | `lstopo --of ascii` | `lstopo --of console` (the documented text output) | hwloc `lstopo-no-graphics.1in` |
| 8 | `perf stat -e node-load-misses` | "where the PMU offers them" | perf_event_open(2): `PERF_COUNT_HW_CACHE_NODE` |
| 9 | `likwid-perfctr -g CACHE`, LIKWID "syntax not verified" | `CACHE` is not a group for Skylake-X in the repository: replaced by `likwid-perfctr -a`; `likwid-bench -t stream -w S0:2GB:8` and `-g MEM_DP` confirmed with the per-processor caveat | LIKWID repository and wiki |
| 10 | Struct examples | Members initialized, one per line (coding style); `Counter` member renamed `value`; a comment on MSVC warning C4324 | compiled: blocks 1, 3, 4 on the three compilers; block 2 (`Counter`) on GCC and Clang, and on MSVC only with `/wd4324`, as the comment says |

Confirmed without change: `hugepages` / `nr_hugepages`, the hugetlbfs mount line, `MAP_HUGETLB`
with `MAP_HUGE_2MB`, `MADV_HUGEPAGE`, `numastat -p`, `numactl` options, `DTLB_LOAD_MISSES.WALK_ACTIVE`
(perf's Skylake-X event list), `bumpalo` 3.20 and its `collections` feature, `Layout::from_size_align`,
`posix_memalign`, BLAS library names (OpenBLAS, BLIS, MKL, AOCL are names only; no claim is made
about them beyond "tuned BLAS").

## Round 3: references/dual-language-idioms.md (library name tables)

Every name was checked to exist with the stated role: `absl::flat_hash_map`, `absl::InlinedVector`,
`absl::btree_map`, `absl::Mutex` (abseil-cpp headers); `boost::unordered_flat_map`,
`boost::container::small_vector`, `boost::intrusive`, `boost::dynamic_bitset`,
`boost::lockfree::spsc_queue` (Boost repositories); `ankerl::unordered_dense` ("fast & densely
stored hashmap and hashset for C++17 and later"); `folly::MicroLock`, `folly::MPMCQueue`,
`folly::ProducerConsumerQueue`, Folly hazard pointers (`folly/synchronization/Hazptr.h`);
`moodycamel::ConcurrentQueue`; `rigtorp::SPSCQueue`; userspace-rcu; Relacy. Crates, with the
version on crates.io on 2026-11-26: parking_lot 0.13.0, flume 0.12.0, crossbeam-channel 0.5.17,
slotmap 1.1.1, slab 0.4.12, bitvec 1.1.1, fixedbitset 0.5.9, tinyvec 1.13.3, arrayvec 0.7.8,
smallvec 1.16.6, intrusive-collections 0.10.3, cxx 1.0.205, autocxx 0.31.0, bindgen 0.73.2,
cbindgen 0.29.4, ahash 0.8.14, rustc-hash 2.1.3, haphazard 0.1.8, crossbeam-epoch 0.9.21,
bytemuck 1.25.2, hashbrown 0.17.2, rtrb 0.4.1, ringbuf 0.6.0, loom 0.7.3.

| # | Was | Now | Source |
|---|---|---|---|
| 1 | `std::unordered_map` "one node per element in every implementation, because the standard requires references to elements to stay valid" (source not re-fetched) | "in the mainstream implementations: rehashing must not invalidate pointers or references" | https://eel.is/c++draft/unord.req.general ("Rehashing invalidates iterators ... but does not invalidate pointers or references to elements") |
| 2 | "`HashMap` (implemented with `hashbrown`)"; "the default SipHash hasher" | "a port of Google's SwissTable"; "SipHash 1-3 as of Rust 1.100, documented as subject to change" | https://doc.rust-lang.org/std/collections/struct.HashMap.html |
| 3 | Branch hints row | `std::hint::select_unpredictable` added (stable); `likely`/`unlikely` still experimental | https://doc.rust-lang.org/std/hint/index.html |
| 4 | Channels row | SPSC queues named on both sides | repositories and crates.io as above |
| 5 | C++ examples | Braces, full names, member initializers, `[[nodiscard]]` | coding-style rule; both blocks compile on GCC 16.2 and Clang 23.1 |

## Round 3: sourced tables (SKILL.md, computer-architecture.md, roofline.py)

Rule applied (BRIEF2): a number stays only with its source, the hardware and the date next to it,
plus the way to measure it on the target; a row without a source is replaced by what could be
sourced or by the measurement command.

Sources fetched and read:

| Short name | Document | What was taken from it |
|---|---|---|
| Intel ORM | Intel 64 and IA-32 Architectures Optimization Reference Manual, volume 1, document 248966-051US, October 2026 (https://cdrdv2.intel.com/v1/dl/getContent/671488) | cache latencies and sizes (tables 2-9, 2-16; 2.6.1.1), TLB entries (tables 2-10, 2-17), 7-cycle second-level TLB hit, allocation widths (Ice Lake 5, Golden Cove 6), 3 loads per cycle and 16 fill buffers on Golden Cove, 2 MB L2 on server Golden Cove, page-split penalty, prefetchers (2.1.1.6) |
| Fog | Agner Fog, "The microarchitecture of Intel, AMD, and VIA CPUs", last updated 2026-05-23 (https://www.agner.org/optimize/microarchitecture.pdf) | branch misprediction penalties (sections 3.8, 3.13) |
| uops.info | https://uops.info/html-instr/XADD_LOCK_M64_R64.html and `VFMADD231PD_YMM_YMM_YMM.html` | `lock xadd` memory latency per core; FMA latency 4, throughput 0.5 |
| AMD HC2024 | B. Cohen, M. Subramony, "Next Generation Zen 5 Core", Hot Chips 2024 (hc2024.hotchips.org) | 8-wide dispatch, 48 KB L1d, 1 MB L2, 32 MB L3 per complex, 4 loads per cycle (2 at 512 bits), 512-bit data path |
| Intel product pages | ark.intel.com specifications of Xeon 6980P (SKU 240777) and Xeon 6780E (SKU 240362) | cores, cache, channels, DIMM speeds, FMA units, base frequency, launch quarter |
| SUSE / AMD | "Optimizing Linux for AMD EPYC 9005 Series Processors with SUSE Linux Enterprise 15 SP6" (documentation.suse.com) | 128 Zen 5 or 192 Zen 5c cores, 12 channels, DDR5-6000, 576 GB/s |
| NVIDIA | product pages for A100, H100, NVLink, Grace | fp64 peaks, memory bandwidth, link bandwidth, core counts |
| Arm, AWS | Neoverse V2 product page; AWS Graviton page | 2 MB L2 per core; Graviton5 192 cores |

amd.com (product pages, the Zen 5 software optimization guide 58455, the EPYC 9005 architecture
overview 58462) did not answer any fetch, so AMD figures come from AMD's Hot Chips slides and the
SUSE document; the AMD Instinct MI300X could not be sourced at all.

| File | Was | Now |
|---|---|---|
| `SKILL.md` | "Numbers that anchor every estimate": 21 latency rows and 7 bandwidth rows labelled as illustrations | A 10-row table "Numbers, with their sources" (cache, TLB, mispredict, `lock xadd`, FMA, DRAM arithmetic, GPU memory, NVLink), each with core and source; the unsourceable rows (DRAM access, mutex, vDSO clock, page fault, context switch, futex wake, TCP, kernel bypass, RDMA, NVMe, data-centre and cross-region round trips, CXL) are replaced by the commands that measure them |
| `references/computer-architecture.md` | A top note calling every figure an illustration; §9 table "from vendor announcements ... not checked" with Diamond Rapids and Venice rows | Each figure in the text carries its source; §4 ladder rebuilt from the Intel and AMD documents; §9 lists six parts or families with source and date, announced-only parts removed; new §11 "Sourced numbers, and how to measure them on the target" with `lscpu`, `lscpu -C`, `getconf -a | grep CACHE`, `/sys/devices/system/cpu/cpu0/cache/`, `numactl --hardware`, STREAM, `likwid-bench -t stream -w S0:1GB:4`, `perf bench sched pipe / syscall basic / futex wake / mem memcpy` |
| `scripts/roofline.py` | Eight presets "not checked against data sheets" | Three presets, each with a comment naming its source and the arithmetic: `xeon-6980p` (8192 GFLOP/s = 128 cores x 2 FMA units x 8 lanes x 2 x 2.0 GHz base; 614.4 GB/s = 12 x 6400 x 8 / 1000), `a100-80gb-sxm` (9,700; 2,039), `h100-sxm` (34,000; 3,350). EPYC, Grace, Graviton and MI300X presets removed: no vendor page gave both ceilings. The docstring lists the measuring commands. Run on Compiler Explorer (Python 3.12) with `--machine xeon-6980p`: ridge 13.333, attainable 102.4 GFLOP/s for 2 FLOPs per 12 bytes, as by hand; an old preset name is rejected by argparse |
| `references/lock-free-and-memory-model.md` §3 | Cost table with "tens of cycles" and "100 ns to µs" | The uops.info `lock xadd` figures with their cores; contended cost described without a number, `perf c2c` named; other durations in the file removed |

Verified for the measuring commands: `lscpu -C, --caches` (lscpu(1)); `LEVEL1_DCACHE_SIZE`,
`LEVEL1_DCACHE_LINESIZE`, `LEVEL2_CACHE_SIZE`, `LEVEL3_CACHE_SIZE` (glibc `posix/getconf.c`);
`coherency_line_size`, `ways_of_associativity`, `shared_cpu_list` under `cache/index*`
(`Documentation/ABI/testing/sysfs-devices-system-cpu`); STREAM "measures sustainable memory
bandwidth" (https://www.cs.virginia.edu/stream/); LIKWID workgroup syntax (LIKWID wiki).
**Impossible without hardware:** measuring any of these values; the files say to measure.

## Round 3: SKILL.md

| # | Was | Now |
|---|---|---|
| 1 | `license: Proprietary` in the header | Removed (maintainer's decision); the header has `name` and `description` only |
| 2 | 371 lines | 357 lines: the numbers section and the TMA tree moved to the references; the reference index now lists every file in `references/`, including the nine shared ones and the new playbook |
| 3 | No single entry point for hot-path review | Section "What a hot path pays for" pointing to `references/hot-path-review-playbook.md` |
| 4 | "p50/p90/p99/p999/max" | "p50/p90/p99/p99.9/p99.99/max with the sample count" |
| 5 | "pointer-chasing through nodes at 100 ns per dependent load" | "one cache miss per dependent load" |

TOP500 figures re-read on https://top500.org/lists/top500/2026/11/ (LineShine 2.198 EF and
13,789,440 cores, El Capitan 1.809, Frontier 1.353, Aurora 1.012, JUPITER Booster 1.000).

## Round 3: low-latency mandate (Parts I items 1, 8, 13, 16; II; IV of the master guideline)

New file `references/hot-path-review-playbook.md`: the seven hot-path costs with the command that
shows each; allocations that hide; leak versus fragmentation; contention and sharing; zero-copy
(Part I item 16); measuring the tail up to p99.99 with HdrHistogram; placement of thread, memory
and device; the slow path. It routes to the existing files and does not repeat them. Allocators,
lock-free structures, networking and kernel bypass, profiling tools and kernel tuning stay at
overview level here, as instructed.

| Statement | Source |
|---|---|
| Small-string capacity 15 (libstdc++, GCC 16.2) and 22 (libc++, Clang 23.1) | measured on Compiler Explorer (`std::string{}.capacity()`) |
| `std::function`: only function pointers and `reference_wrapper` are guaranteed to be stored without allocation | https://en.cppreference.com/w/cpp/utility/functional/function/function |
| `shared_ptr<T>(new T)` at least two allocations, `make_shared` typically one | https://en.cppreference.com/w/cpp/memory/shared_ptr/make_shared |
| LeakSanitizer with `-fsanitize=address` or stand-alone `-fsanitize=leak` | https://clang.llvm.org/docs/LeakSanitizer.html |
| `PTHREAD_PRIO_INHERIT` | pthread_mutexattr_getprotocol(3p) |
| `sendfile` (in-kernel copy; input must support mmap-like operations), `splice` (one end a pipe), `MSG_ZEROCOPY` (effective above about 10 KB) | sendfile(2), splice(2), https://docs.kernel.org/networking/msg_zerocopy.html |
| FlatBuffers, Cap'n Proto, Simple Binary Encoding; rkyv 0.8.18, zerocopy 0.8.66, bytemuck 1.25.2 | project READMEs; crates.io |
| HdrHistogram_c calls `hdr_init`, `hdr_record_value`, `hdr_record_corrected_value`, `hdr_value_at_percentile`, `hdr_max`, `hdr_close` | https://github.com/HdrHistogram/HdrHistogram_c (`include/hdr/hdr_histogram.h`); **not compiled**: the library is not on Compiler Explorer, and the block is marked as a sketch |
| NIC NUMA node file, -1 when unknown | `Documentation/ABI/testing/sysfs-bus-pci` (`numa_node`) |
| The `decode` example | compiled on GCC 16.2, Clang 23.1 and MSVC 19.51 (`/std:c++20 /W4 /WX`); run on GCC and Clang with a test `main` (exit 0); the generated code at `-O2` has one 8-byte load and no `memcpy` call on both |

Other additions for the mandate: socket-option table and the `perf bench` suites in
`os-and-kernel-tuning.md`; libnuma calls (`numa_alloc_onnode`, `numa_alloc_local`, `numa_free`,
`numa_run_on_node`, numa(3)) and the pool resources in `memory-and-cache.md`; p99.99 in
`latency-budgets-and-tails.md` §9, `assets/perf-review-checklist.md` and
`assets/optimization-report-template.md`; SPSC queue names in `dual-language-idioms.md`; a line on
CUDA 13.5's tile programming model in `gpu-and-accelerators.md`.

`NOTICE.md` (new) names the four books whose tables of contents were used as topic checklists and
the skill pack folders compared against; it states that nothing was copied. No error is reported
against the books, because only their tables of contents were read. In the skill pack nothing was
carried over, so nothing was checked for errors there.

## Round 3: coding style (kit/.claude/rules/coding-style.md)

Examples were brought in line where the skill's style differed: braces on every body, full words
instead of one-letter names, members initialized where declared, `[[nodiscard]]` on functions whose
result must be used, no result silently dropped.

| File | Blocks changed | Compiled |
|---|---|---|
| `lock-free-and-memory-model.md` | CAS `push`, `SpscRing`, seqlock (`sequence`, `words`, `word_count`) | GCC 16.2, Clang 23.1, MSVC 19.51; run on GCC and Clang (push; ring with two threads and 100,000 items; seqlock with a writer and a reader, 200,000 writes, no torn read); ThreadSanitizer on Clang 23.1: no report for the ring and the seqlock |
| `simd-and-vectorization.md` | C++26 `scale` and `dot`; Highway `ScaleImpl` | `scale`, `dot`: GCC 16.2 `-std=c++26`, also with `-march=x86-64-v3`, run with exact results; `ScaleImpl`: GCC 16.2 and Clang 23.1 with Highway trunk, run |
| `os-and-kernel-tuning.md`, `memory-and-cache.md`, `dual-language-idioms.md` | see their sections above | GCC 16.2 and Clang 23.1 |

Also in `simd-and-vectorization.md`: AVX10.2 and APX rows now cite Intel's specification and the
GCC manual instead of "announced"; Vc is described as in maintenance mode (its README), EVE as a
C++20 library, xsimd from its README. The round-2 "Not verified (kept)" items of that file are now
confirmed: rustc `-C remark` (https://doc.rust-lang.org/rustc/codegen-options/, which has no
fast-math option), GCC `-fopt-info-vec-missed` (GCC manual, Developer Options), Clang `-Rpass`,
`-Rpass-missed`, `-Rpass-analysis` (Clang user's manual), `cargo-show-asm` 0.2.65, `wide` 1.7.1,
`fearless_simd` 1.3.0, `pulp` 0.22.3, `multiversion` 0.9.2 (the example was compiled with 0.8.1 in
round 2; the attribute syntax was not re-run against 0.9), `_mm_load_ps` 16-byte and
`_mm256_load_ps` 32-byte alignment (core::arch pages). For `lock-free-and-memory-model.md`: herd7
(herdtools7 README) and CppMem (its help page) confirmed.

## Round 3: remaining round-2 notes marked "not re-fetched"

| Round-2 note | Now |
|---|---|
| Rust default representation gives no field-order guarantee | Confirmed: "The only data layout guarantees made by this representation are those required for soundness" (https://doc.rust-lang.org/reference/type-layout.html) |
| Rust integer overflow | Confirmed (reference, `expr.operator.int-overflow`) |
| `_mm_prefetch` is a stable function in `core::arch::x86_64` | Confirmed (since 1.27.0) |
| glibc 2.34 merged libpthread into libc | Confirmed (glibc NEWS for 2.34) |
| MemorySanitizer and an instrumented standard library | Confirmed (Clang documentation describes linking an instrumented libc++) |
| Dean and Barroso, "The Tail at Scale", CACM 56(2), 2013 | Confirmed (Crossref, doi 10.1145/2408776.2408794) |
| 5-level paging | Confirmed (https://docs.kernel.org/arch/x86/x86_64/5level-paging.html) |
| `monotonic_buffer_resource` upstream; `std::aligned_alloc` | Confirmed (cppreference) |

## Round 3: status of every open item

"What 'unconfirmed' still stands": 1 (AVX10.2/APX per product) closed with Intel's specification
and the GCC manual, no product named; 2 (server-CPU table) closed, sourced; 3 (roofline presets)
closed, three sourced presets; 4 (`perf_triage.sh` parsing) closed against the man page and perf's
source, real-PMU run impossible here; 5 (DRA and other manifests) closed against the documentation,
applying them impossible here; 6 (items from memory) all confirmed; 7 (order-of-magnitude table)
replaced by a sourced table.

"Depth of review": the three spot-checked files and the four partly checked files each had a full
pass above.

"For the maintainer to decide": 1 SKILL.md is 357 lines; 2 the licence line is removed; 3 the
tables stay, sourced; 4 the full pass was done from documentation; 5 the seqlock keeps the
atomic-words version, with a labelled note on the plain-payload form.

What remains, and only because it needs hardware or a service this machine does not have:

1. Running `perf_triage.sh` against a real Linux PMU (needs Linux with `perf`).
2. Building and running the MPI example against an MPI library, and the HdrHistogram sketch
   (neither library is on Compiler Explorer); running any CUDA code (needs a GPU toolchain).
3. Applying the Kubernetes and Slurm fragments to a cluster.
4. Measuring the machine-specific quantities the skill tells the reader to measure.
5. Compiling the Rust lines that need crates the Rust Playground does not carry (`core_affinity`,
   `mimalloc`, `bumpalo` with its `collections` feature, `loom`); their signatures were checked on
   docs.rs. `tikv_jemallocator::Jemalloc` was confirmed only by the existence of its documentation
   page.
6. Sources that did not answer: amd.com (so no AMD product page), developer.codeplay.com,
   mpich.org, developer.arm.com (script-only pages), the PyTorch documentation page. Statements
   that depended on them were removed or re-sourced, as listed above.

Compile totals for round 3: 14 C++ blocks compiled as published on GCC 16.2 and Clang 23.1
(lock-free 3, simd 3 of which 2 on GCC only as C++26, os 2, memory 4, dual 2, playbook 1, OpenMP 1
with `-fopenmp`), 8 of them also on MSVC 19.51 (lock-free 3, memory 3 plus `Counter` with
`/wd4324`, playbook 1); 9 test programs run (the two C++26 ones on GCC only), 2 under ThreadSanitizer; 1 block
(MPI) compiled against a stub only. `roofline.py` and the `--help` of the other three Python
scripts ran on Compiler Explorer's Python 3.12. `bash eng/check-kit.sh` reports nothing for this
skill.

## Addendum (2026-11-28), `lock-free-and-memory-model.md`

Added a note under the seqlock: GCC warns that `std::atomic_thread_fence` is not supported with
`-fsanitize=thread` (`-Wtsan`, an error under `-Werror`), so the fence version must be tested under TSan
with Clang or with `-Wno-error=tsan`. Checked by compiling the fence and a store with
`-fsanitize=thread -Wall -Werror` on Compiler Explorer: GCC 16.2 fails, Clang 23.1 builds and runs. The
note points to the fence-free variant in `cpp-lock-free-concurrency`.

## Addendum (2026-11-30), pointers to the new skills

`SKILL.md` gained a second routing table naming the skill that covers each overview topic in depth.
`os-and-kernel-tuning.md` now notes that `isolcpus=domain` cannot be undone without a reboot and that the
kernel documentation recommends cpuset isolated partitions for run-time changes (its "Deprecated - use
cpusets instead" line was present up to 7.1 and removed in 7.2: verified per tag by the
`cpp-os-kernel-tuning` review). `profiling-methodology.md` and `schedulers-and-clusters.md` point to
`cpp-profiling-observability` and `cpp-os-kernel-tuning/references/orchestration.md`.

## Final revision (2026-11-30)

Second, independent pass over every file of the skill (`SKILL.md`, `NOTICE.md`, 13 own references,
3 assets, 5 scripts), read in full. The nine shared references are logged in
`shared-cpp-references.md` and are byte-identical to the `advanced-cpp-engineering` copies (`cmp`).

### Changes

| File | Was | Now | Source |
|---|---|---|---|
| `references/os-and-kernel-tuning.md` §3 | keep `sched_rt_runtime_us` at 950000 of 1000000, "which leaves 5% for non-real-time tasks" | up to 6.11 that value throttled real-time tasks; from 6.12 the per-CPU fair server (50 ms in 1000 ms) keeps fair-class tasks running; without `CONFIG_RT_GROUP_SCHED` the value "only serves for admission control of deadline tasks" (wording since 6.14); pointer to `cpp-os-kernel-tuning` | `Documentation/scheduler/sched-rt-group.rst` diffed at v6.13 / v6.14 / v7.3; `sched-deadline.rst` 4.1 (v7.3); `kernel/sched/rt.c` v6.11 and v6.12 (throttling moved under `#ifdef CONFIG_RT_GROUP_SCHED`); `kernel/sched/deadline.c` v7.3 (50 ms / 1000 ms); `kernel/sched/debug.c` v7.3 (`fair_server` files); FACTS.md |
| `references/os-and-kernel-tuning.md` §4 | `systemctl stop irqbalance  # otherwise it will undo your work` | irqbalance already keeps interrupts off isolated and `nohz_full` CPUs when `IRQBALANCE_BANNED_CPULIST` is unset, but rewrites the affinity of every IRQ it balances, including hand-set ones: exclude those with `--banirq=<n>` or stop it | `irqbalance.1` in the project repository (master): `IRQBALANCE_BANNED_CPULIST`, `--banirq`, `--banmod`; consistent with `cpp-os-kernel-tuning/references/linux-cpu-isolation.md` |
| `references/os-and-kernel-tuning.md` §11 | comment: a bpftrace script "that records ustack()", code prints `kstack`; "on the isolated core" while the filter is a thread id | comment matches the code (kernel stack each time the hot thread is switched out; add `ustack` for the user-space path); syntax cited to the 0.27.1 manual | bpftrace v0.27.1 `docs/stdlib.md` (`kstack`, `print(T val)`) and `docs/language.md` (`args.field`); FACTS.md (bpftrace 0.27.1) |
| `references/os-and-kernel-tuning.md` §1, `computer-architecture.md` §11 | the `perf bench` suites' "output is in microseconds per operation" | `sched pipe` and `syscall basic` print usecs/op; `futex wake` prints the time to wake all waiters in ms | `tools/perf/bench/sched-pipe.c`, `syscall.c` (`usecs/op`) and `futex-wake.c` (`Wokeup %d of %d threads in %.4f ms`) at v7.3 |
| `references/profiling-methodology.md` §3 | `AMDuProfCLI info --list collect-configs` and `AMDuProfCLI collect --config tbp -o out ./app` (from AMD's user guide 57368, which today's reviewers could not read as text) | removed; replaced with the perf IBS route `perf record -e ibs_op/cnt_ctl=1/ -c 100000 -- ./app` (per-process from Linux 6.2; CAP_PERFMON or CAP_SYS_ADMIN) and a pointer to the installed `AMDuProfCLI --help`; `PipelineL1`/`L2` now said to exist for Zen 4, 5 and 6 | `tools/perf/Documentation/perf-amd-ibs.txt` v7.3 (privilege, `cnt_ctl`, per-process upstream v6.2); `tools/perf/pmu-events/arch/x86/amdzen{4,5,6}/pipeline.json` v7.3; same route as `cpp-profiling-observability/references/profilers-and-instrumentation.md` |
| `references/profiling-methodology.md` §6 | `heaptrack ./app && heaptrack_gui heaptrack.app.*.gz` | writes `heaptrack.app.<pid>.zst`, or `.gz` when heaptrack was built without zstd or the `zstd` tool is missing | heaptrack `src/track/heaptrack.sh.cmake` (master): `output_suffix="gz"`, switched to `zst` only if `@ZSTD_FOUND@` is TRUE and `command -v zstd` succeeds; `CMakeLists.txt` (`find_package(ZSTD)`, RECOMMENDED) |
| `references/hot-path-review-playbook.md` | lock row: "`perf lock`" as a tool for futex waits; HdrHistogram sketch ignored the results of `hdr_init` (0, `EINVAL` or `ENOMEM`), `hdr_record_value` and `hdr_record_corrected_value` (false when out of range) | `perf trace -s -e futex`, `perf lock` marked kernel-only; the sketch checks each result (stop when `hdr_init` fails, count out-of-range values) and was compiled against the library's header | perf-lock(1) v7.3; `include/hdr/hdr_histogram.h` (HdrHistogram_c main): return values; FACTS.md |
| `references/latency-budgets-and-tails.md` §5 step 3 and §8 | "the tail is dominated by the worst stage. Budget the mean by addition and the tail by the maximum"; §8: the p99 of the sum is "usually below the sum of the p99s" for independent stages | the end-to-end p99 is never below the largest stage p99 (stage times are non-negative, so A + B ≥ A on every request), so a stage budget above the target is a breach; it equals the sum of stage p99s when the stages are slow together, and for independent stages it can be below or above that sum (worked counterexample: two stages each slow with probability 0.6% have p99 = 0, yet 1 - 0.994² = 1.2% of requests are slow); plan with stage budgets summing below the target, then measure end to end | arithmetic shown in the text (quantile monotonicity under pointwise dominance; quantiles add for comonotonic variables and are not subadditive in general, the standard result behind value-at-risk's lack of subadditivity: Artzner, Delbaen, Eber and Heath, "Coherent Measures of Risk", Mathematical Finance 9(3), 1999); internal contradiction with §8 resolved |
| `assets/latency-budget-template.md` | "Sum of p99s: never the real p99 — see §4" (wrong cross-reference, and "never" is false for stages that are slow together) | "not the end-to-end p99, which is at least the largest stage p99 and can exceed this sum: measure it" with the reference to §8 | as above |
| `references/dual-language-idioms.md` §9 | catching a foreign exception with `catch_unwind`, or a Rust panic with C++ `try`/`catch`, "is undefined" | `catch_unwind` on a C++ exception either aborts or returns an opaque `Err`, unspecified which; the reference gives no guarantee when foreign code catches, disposes of or rethrows a Rust panic | Rust reference, `panic.html` ([panic.unwind.ffi.catch-foreign], [panic.unwind.ffi.dispose-panic]); `std::panic::catch_unwind` documentation |
| `references/memory-and-cache.md` §5 | naive matmul: "B is traversed column-wise → one miss per element, no reuse" | one cache line per element of B (row-major); every access misses once a column's lines no longer fit in the cache | Demaine (2002), theorem 4 and its discussion |
| `assets/perf-review-checklist.md` | "a backoff and a bounded spin count" | a bound set in time, not iterations (one `PAUSE` is 9 to 165 cycles depending on the core) | `cpp-hot-path-semantics.md` PAUSE row (uops.info); consistency with that file and `lock-free-and-memory-model.md` |
| `NOTICE.md` | named `docs/reviews/low-latency-hpc-engineering.md` "in the kit's repository" (a path that does not ship with the kit) | sources are named next to the facts; the complete list is in the review log of the kit's source repository, which is not copied into repositories that use the kit | FOLLOWUPS item |
| `scripts/latency_stats.py` | coordinated-omission expansion silently capped at 1,000,000 synthetic samples per sample; the `--compare` file was not labelled CO-corrected when the correction applied to it | a warning names the samples that hit the cap and says the corrected tail is understated (usual cause: `--interval` in another unit); the label says "(CO-corrected)" | error-handling rule (no silent failure); HdrHistogram_c `hdr_record_corrected_values` (`missing_value >= expected_interval`, the rule the script implements) |
| `references/memory-and-cache.md` §8 | the `madvise` and `mmap` call shapes were shown with their results unused and no word about failure | the text says to check each result (`madvise` returns -1; `mmap` returns `MAP_FAILED` when the reserved pool has no free huge page) | mmap(2), madvise(2); kernel `Documentation/admin-guide/mm/hugetlbpage.rst` |
| `scripts/roofline.py` | `--seconds` silently ignored in per-element mode without `--elements` | a note on stderr says why it was ignored | same rule |

### Scripts, re-read and run

All four Python scripts were run on Compiler Explorer's CPython 3.13 (`python313`, with
`executeParameters` for arguments and standard input):

- `latency_stats.py`: 3,000 synthetic samples with a 1% slow mode: percentiles, CV², bootstrap CIs
  and histogram as documented; a driver run of `--compare` with `--correct-co --interval 200`
  (3,000 -> 3,415 and 3,359 samples, Mann-Whitney and bootstrap CI of the median difference
  printed, both files labelled CO-corrected); a sample of 1,500,000 with `--interval 1` triggers
  the new cap warning. The CO rule matches HdrHistogram_c (`>=`).
- `roofline.py`: `--machine xeon-6980p` (ridge 13.333, AI 0.25, memory-bound, 153.6 GFLOP/s
  attainable) and the totals form (5.185 FLOP/byte, 43.5% of attainable); the new note appears
  when `--seconds` has no total. Presets re-checked: Xeon 6980P 128 cores, 2 AVX-512 FMA units,
  2.0 GHz, 12 x DDR5-6400; A100 80GB SXM 9.7 TFLOPS fp64, 2,039 GB/s; H100 SXM 34 TFLOPS, 3.35 TB/s.
- `scaling_analysis.py`: the docstring's sweep (USL N* = 32.0, retrograde region detected,
  Gustafson flagged degenerate) and the inline form without N = 1 (note printed). No change.
- `struct_layout.py`: `active:bool,price:f64,id:u32` gives 24 B and 16 B after `--reorder`,
  matching the `static_assert` in `memory-and-cache.md`; the `--shared head,tail` check reports
  false sharing on line 0. No change.
- `perf_triage.sh`: re-read against perf-stat(1) "CSV FORMAT" (`-x`, stderr output, metric lines
  with empty leading fields), hybrid PMU names and modifiers; `bash -n` clean. No change.

### Re-verified and found correct (in bulk)

- TOP500 November 2026 (top500.org list page): LineShine 2,198.40 PF with 13,789,440 cores,
  El Capitan 1,809.00, Frontier 1,353.00, Aurora 1,012.00, JUPITER Booster 1,000.00.
- NVLink per-GPU bandwidth 900 / 1,800 / 3,000 GB/s for the 4th / 5th / 6th generation (nvidia.com
  NVLink page, re-fetched); CUDA Programming Guide v13.5 with "Writing Tile Kernels",
  `__tile_global__` and `__tile__` (docs.nvidia.com).
- AMD Zen 4/5/6 `PipelineL1`/`PipelineL2` and Arm `TopdownL1` metric groups (perf pmu-events v7.3).
- `nohz_full` offloads RCU callbacks and keeps the boot CPU out (kernel-parameters v7.3); residual
  tick "every second or so" (`Documentation/timers/no_hz.rst` v7.3).
- GCC 16 `-march=novalake` enables APX_F, AVX10.1 and AVX10.2 (GCC 16 release notes); Highway
  example compiled against Compiler Explorer's `highway` trunk on GCC 16.2 and Clang 23.1;
  `std::simd` blocks compiled on GCC 16.2 (`-std=c++26`).
- GCC 16.2 warns about `#pragma omp` without `-fopenmp` under `-Wall`, Clang 23.1 does not
  (compiled both ways).
- Rust: `std::hint::cold_path` and `std::hint::select_unpredictable` compile on stable (Playground,
  Rust 1.100.1).
- Latency-budget arithmetic in `latency-budgets-and-tails.md` (Little's law, M/M/1 table, the 1.2x
  throughput example, fan-out to p99.95 and p99.92, N-1 headroom) recomputed.
- No `assert` with a side effect, no conflict marker, no repeated paragraph (scripted scan).

### Compiled on 2026-11-30 (Compiler Explorer)

| File | Blocks | GCC 16.2 | Clang 23.1 | MSVC 19.51 |
|---|---|---|---|---|
| `os-and-kernel-tuning.md` | 2 | ok | ok | |
| `memory-and-cache.md` | 4 | ok | ok | C4324 on the `alignas(64)` counter, as the text says |
| `lock-free-and-memory-model.md` | 3 | ok | ok | ok |
| `hot-path-review-playbook.md` decode example | 1 | ok | ok | ok |
| HdrHistogram sketch (new) against `hdr_histogram.h` | 1 | ok (not linked) | ok (not linked) | |
| `dual-language-idioms.md` | 2 | ok | ok | |
| `simd-and-vectorization.md` (`-std=c++26`; Highway with the library) | 3 | ok | Highway ok | |
| `parallel-and-distributed-hpc.md` OpenMP example | 1 | ok with `-fopenmp`; `-Werror=unknown-pragmas` without | ok both ways | |

Not settled here: nothing.
