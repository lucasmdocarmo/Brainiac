# Log: cpp-debugging (new skill)

Written 2026-11-27. Files: `kit/.claude/skills/cpp-debugging/SKILL.md`, `NOTICE.md` and eight files
under `references/`. This log records how it was checked, the sources per file, what was compiled
and where, what could not be compiled or executed, errors found in the inputs, and what is left
open.

## 1. How it was checked

- Pages were fetched with `curl` and read as text. Clang, LLVM and libc++ pages were taken from the
  23.1.0 release documentation (`releases.llvm.org/23.1.0/...`), not from the trunk site, because
  the trunk pages already describe Clang 24. Run-time option defaults were read from the
  `compiler-rt` flag tables (`*_flags.inc`) on the main branch; LLDB options from `release/23.x`.
- Versions on 2026-11-27: GDB 18.1 (sourceware.org/gdb), Valgrind 3.28.0 (valgrind.org), rr 5.10.0
  (released 2026-10-15), elfutils 0.198, AFL++ 5.03c (2026-09-02), FuzzTest release 2026-06-29,
  honggfuzz (latest numbered tag 2.6; repository pushed 2026-09-25), C-Vise 2.12.0, RenderDoc 1.47
  (2026-10-31); release data from the GitHub API.
- C++ examples were compiled and run through the Compiler Explorer API by a script that reads
  directives placed in HTML comments before each code block (invisible in rendered markdown): which
  configurations to build, extra translation units, and sanitizer or fuzzer runs with arguments,
  environment and the expected text or exit status. The published blocks were extracted from the
  finished files and run again at the end, so what is in the kit is what was compiled.

  | Name | Compiler | Flags of the default run |
  |---|---|---|
  | gcc | GCC 16.2 (libstdc++ 16) | `-std=c++NN -Wall -Wextra -Wpedantic -Werror -pthread` |
  | clang | Clang 23.1 (libstdc++ 15) | the same |
  | libcxx | Clang 23.1 (libc++ 23) | the same, `-stdlib=libc++` |
  | msvc | MSVC 19.51 | `/std:c++NN` (`c++latest` for C++23) `/W4 /WX /permissive- /EHsc` |

  The default run requires a clean compile and exit status 0. Sanitizer and fuzzer runs are
  additional and each asserts a report text or an exit status.

## 2. Examples: 19 programs, 175 runs, 0 failures in the final pass

| File | Program | Default configs | Additional runs (all as expected) |
|---|---|---|---|
| sanitizers-memory.md | ASan defect per argument (8 defects) | 4 | 21: each defect on GCC and Clang; use-after-return disabled by option; container overflow with and without `_GLIBCXX_SANITIZE_VECTOR` and on libc++; leak; clean runs |
| sanitizers-memory.md | annotated fixed-capacity stack | 4 | 5 (ASan, three libraries) |
| sanitizers-memory.md | initialisation order, two translation units | none by design | 5: plain run exits 139 on libstdc++ (GCC, Clang), prints 0 characters on libc++; ASan report on GCC and Clang |
| sanitizers-memory.md | MSan partially initialised struct | 4 | 2 (Clang MSan) |
| sanitizers-ub-threads-realtime.md | UBSan defect per argument (10) | 4 | 26: per compiler; recover mode exit 0; trap mode exit 132; `float-cast-overflow` absent from GCC's group; `vptr` absent from Clang's group; `x + 1 > x` not reported by GCC at `-O0` |
| sanitizers-ub-threads-realtime.md | TSan race and lock order | 4 | 7 |
| sanitizers-ub-threads-realtime.md | RealtimeSanitizer | 4 | 3 (Clang, both libraries) |
| sanitizers-ub-threads-realtime.md | TypeSanitizer | 4 | 2 |
| sanitizers-ub-threads-realtime.md | library assertion modes | 4 | 6 (`_GLIBCXX_ASSERTIONS`, `_GLIBCXX_DEBUG`, libc++ fast and debug modes) |
| gdb-and-rr.md | target for pretty-printers | 4 | |
| core-dumps-and-debug-info.md | build ID from program headers | 4 | 3 (Clang prints "none" without `-Wl,--build-id`) |
| core-dumps-and-debug-info.md | `std::stacktrace` | 4 (GCC and Clang with `-lstdc++exp`; libc++ takes the fallback; MSVC with `/Zi`) | 1 |
| core-dumps-and-debug-info.md | crash handler | 4 (MSVC builds the fallback `main`) | 3 (`SIGSEGV` exit 139, `SIGABRT` exit 134) |
| concurrency-debugging.md | lock hierarchy | 4 | 4 (violation aborts; clean under TSan) |
| concurrency-debugging.md | stress harness | 4 | 2 (TSan) |
| method-and-triage.md | strict-aliasing result by optimisation level | 4 | 8 (`-O0`, `-O2`, `-fno-strict-aliasing` on both compilers; TypeSanitizer; ASan+UBSan silent) |
| method-and-triage.md | ODR violation, two translation units | none by design | 3 (garbage output with exit 0; ASan stack-buffer-overflow) |
| fuzzing.md | parser target with properties | 4 | 4 (libFuzzer 50000 runs clean on both libraries; planted defect found; ASan+UBSan on GCC) |
| fuzzing.md | stateful target against a model | 4 | 2 (clean; planted defect found by the model comparison) |

Additional runs that are not published as blocks:

- GCC 16.2 `-flto` on the ODR example: the `-Wodr` warning text quoted in the file was read from
  the link output. Clang 23.1 `-flto` gave no diagnostic.
- GCC 16.2 `-fsanitize=thread` with `std::atomic_thread_fence`: the `-Wtsan` warning text.
- Clang 23.1 `-Wfunction-effects` on the RealtimeSanitizer example: the diagnostic text.
- `std::stacktrace` without `-lstdc++exp` on GCC 16.2: undefined references at link time.
- The stress harness with its lock removed: mismatch in three native runs, TSan report.

Not compiled or executed:

- Every GDB, LLDB, WinDbg, rr, Valgrind, coredumpctl, strace, AFL++ and honggfuzz command: no such
  tool is available in the writing environment. Each is marked "not executed here" and was checked
  against the manual or source named in the file.
- The Python pretty-printer in `gdb-and-rr.md` (no GDB); its API calls follow the GDB manual's
  "Writing a Pretty-Printer" and `gdb.printing` pages.
- The FuzzTest snippet (not a Compiler Explorer library); fenced so that it is not mistaken for a
  compiled block.
- HWASan, MTE and MemTagSanitizer: no AArch64 execution; described from the Clang, LLVM, GCC and
  kernel documentation.
- MSVC `/fsanitize=address`, `/RTC`, Time Travel Debugging: described from Microsoft Learn.

## 3. Sources fetched, per file

Each reference file ends with its source list. In summary:

- `gdb-and-rr.md`: about 80 nodes of "Debugging with GDB" (current, GDB 18); GCC 16.2 debugging and
  optimisation options; kernel Yama documentation; rr site, README, wiki (Usage, Building And
  Installing, Will rr work on my system, Zen, Docker) and `src/RecordCommand.cc`.
- `lldb-windbg-visual-studio.md`: LLDB command map, tutorial, formatting, remote, man page; LLDB
  23 `Options.td` and related sources; about 25 Microsoft Learn pages; renderdoc.org.
- `core-dumps-and-debug-info.md`: man-pages core(5), sigaction(2), sigaltstack(2),
  signal-safety(7), backtrace(3), dl_iterate_phdr(3), elf(5), ldd(1), strace(1), ltrace(1),
  gcore(1), gstack(1); systemd coredumpctl(1), systemd-coredump(8), coredump.conf(5); binutils
  readelf, objcopy, ld, addr2line; dwz(1); elfutils sources and debuginfod pages; GDB separate
  debug files, MiniDebugInfo, index files, debuginfod; dwarfstd.org; cppreference; libstdc++ and
  libc++ status pages; kernel `debug.exception-trace`.
- `sanitizers-*.md`: Clang 23.1 pages for every sanitizer, Function Effect Analysis, Thread Safety
  Analysis; LLVM GWP-ASan, MemTagSanitizer, Scudo; `compiler-rt` flag tables; 22 pages of the
  sanitizer wiki; GCC 16.2 instrumentation and warning options; libstdc++ macros and debug mode;
  libc++ hardening; kernel MTE documentation; TCMalloc GWP-ASan; Microsoft ASan pages; Valgrind
  3.28 manual; glibc manual.
- `concurrency-debugging.md`: glibc `struct_mutex.h` and `nptl-printers.py`; man-pages; Clang TSA.
- `method-and-triage.md`: GCC optimisation, code generation, warning, attribute and developer
  options; gcc.gnu.org/bugs; Clang attribute and diagnostics references; LLVM OptBisect; C-Vise and
  C-Reduce READMEs; libstdc++ dual ABI; cppreference.
- `fuzzing.md`: LLVM 23.1 libFuzzer page and `FuzzerFlags.def`; AFL++ README, fuzzing_in_depth,
  persistent mode; honggfuzz README and USAGE; FuzzTest README, CMake quick start, domains,
  Centipede README; google/fuzzing documents; OSS-Fuzz documentation.

## 4. Things found by running code that the documentation does not say plainly

- Clang 23.1 `-fsanitize=undefined` does not report a wrong downcast: `vptr` is documented as
  outside the group in 23.1 and the run confirms it. GCC 16.2 reports it.
- GCC 16.2 `-fsanitize=undefined` does not report a float-to-int overflow (documented) and does not
  report `x + 1 > x` even at `-O0` (folded before instrumentation; confirmed).
- At `-O1`, both compilers deleted a `malloc`/`free`/`free` sequence, folded reads of an internal
  all-zero array, and Clang kept a scoped local in a register: none of those defects reached ASan.
- A leak of a single block was not reported by LSan on GCC 16.2 (a stale copy of the pointer was
  still visible); leaking several blocks through one pointer is reported on both compilers.
- libstdc++ `std::vector` is annotated for ASan only with `_GLIBCXX_SANITIZE_VECTOR` (GCC and Clang
  with libstdc++ 15 and 16); libc++ 23 is annotated by default.
- The initialisation-order example crashes with `SIGSEGV` on libstdc++ and silently yields an empty
  string on libc++, without a sanitizer.
- Compiler Explorer's Clang 23.1 driver does not pass `--build-id` to the linker; its GCC 16.2 does.
- `std::stacktrace`: libstdc++ needs `-lstdc++exp`; libc++ 23 does not define `__cpp_lib_stacktrace`.
- In a fuzz target, a buffer that is written and never read was removed by the optimiser together
  with the overflow into it; the first version of the planted defect was found only by an explicit
  length check. A first planted defect in the stateful target was detectable by nothing.
- libFuzzer reached the planted parser defect within the service's time limit with `-max_len=32`
  and not with `-max_len=256`.

## 5. Errors found in the inputs

### Skill pack (`low-level-dev-skills`)

| Where | What it says | What is right | Source |
|---|---|---|---|
| `debuggers/gdb` | `record` then `run` | recording needs a running process: `start`, then `record` | GDB, Process Record and Replay |
| `debuggers/gdb` | `target record-btrace pt` | `record btrace pt` | same |
| `debuggers/gdb/references/scripting.md` | scripts can be placed in `~/.gdb_scripts/` | no such directory in GDB; auto-loading is by `objfile-gdb.py`, `.debug_gdb_scripts` and the safe path | GDB, Auto-loading |
| `debuggers/gdb/references/cheatsheet.md` | `print arr@N` | the left operand is the first element: `p arr[0]@N` or `p *ptr@N` | GDB, Arrays |
| `debuggers/gdb`, `core-dumps` | `sudo apt install ...`, `sudo sysctl -w kernel.core_pattern=...` given as steps | machine-wide changes; the kit describes them as the administrator's | kit safety rules |
| `debuggers/lldb/references/gdb-lldb-map.md` | `set scheduler-locking on` = `settings set target.process.thread.step-in-avoid-nodebug true` | unrelated setting; LLDB has `--run-mode` per step command | LLDB `Options.td` |
| same | `set print pretty on` = `settings set target.max-children-count 30`; `set pagination off` = `settings set term-width 0` | unrelated settings | LLDB settings |
| same | `bt full` = `bt -e true` | `--extended` requests an extended backtrace, not locals | LLDB `Options.td` |
| same | `b foo -c 'x > 0'` | the `b` alias takes no `-c`; use `breakpoint set --name foo --condition` | LLDB command map |
| `debuggers/core-dumps` | `gdb -batch -ex 'info signal'` to see the signal of a core | `info signals` prints the signal handling table; the signal is in `$_siginfo` | GDB, Signals |
| `debuggers/debug-optimized-builds` | GDB backtraces show "(inlined by)" frames | that wording is `addr2line -i` output; GDB shows inlined calls as ordinary frames | GDB, Inline Functions |
| same | `scheduler-locking` default is `off` | the default is `replay` | GDB, All-Stop Mode |
| same | `__attribute__((used))` on a local variable keeps it visible | the attribute applies to functions and static-storage variables; not used in the skill | GCC attributes |
| same | CMake Release is `-O2 -DNDEBUG` | not carried over; CMake's defaults are documented in `cpp-build-tooling` | |
| `debuggers/dwarf-debug-format` | `.debug_types` is "DWARF 4+" | DWARF 5 merged type units into `.debug_info` | dwarfstd.org |
| same | `readelf -n prog \| grep debuglink` | the debug link is a section, not a note: `readelf --debug-dump=links` | readelf(1) |
| `runtimes/sanitizers` | `gcc -fsanitize=undefined,integer`, `unsigned-integer-overflow` on GCC | Clang-only checks | GCC manual |
| same | `clang -fsanitize=gwp-asan` | no such option; GWP-ASan is part of an allocator | LLVM GWP-ASan |
| same | "Use `msan-libs` toolchain from LLVM" | no such toolchain; build libc++ with `LLVM_USE_SANITIZER` | sanitizer wiki |
| same | `-fsanitize-address-use-after-return` with no value, "slow" | takes `never\|runtime\|always`, default `runtime`; detection is on by default on Linux | Clang 23.1 |
| `runtimes/sanitizers/references/flags.md` | TSan `history_size` default 1 | default 0 | Clang 23.1, `tsan_flags.inc` |
| same | `quarantine_size_mb` default 256 | default -1 (the run-time chooses) | `asan_flags.inc` |
| same | HWASan platform "arm64 with TBI/MTE"; overhead figures | also a limited x86-64 mode; no figures in the documentation, so none repeated | Clang 23.1 |
| `runtimes/fuzzing` | "return 0 (non-zero means discard input)" | values other than 0 and -1 are reserved; -1 rejects | libFuzzer |
| same | `-fsanitize=fuzzer,dataflow` with `LIBFUZZER_DATAFLOW_TRACE=1` | no such environment variable in the libFuzzer documentation; not carried over | libFuzzer |
| same | AFL persistent-mode example reads into `&buf` of a null pointer | defective code; the documented macros are named instead | AFL++ persistent mode |
| `runtimes/fuzzing/references/targets.md` | `-max_len` default 4096 | default 0: guessed from the corpus, 4096 only without one | libFuzzer |
| `profilers/strace-ltrace` | `strace -f -p ./myapp` | `-p` takes a PID | strace(1) |
| same | `strace -e trace=ipc,shm` | `shm` is not a class | strace(1) |
| `debuggers/core-dumps`, others | recommend `ldd` freely | ldd(1) warns never to use it on an untrusted executable | ldd(1) |

### Books

| Book | What it says | What is right | Source |
|---|---|---|---|
| Modern C++ Debugging | `(gdb) target record-full` to enable recording | `record` or `record full` | GDB manual |
| same | ThreadSanitizer on Windows with `clang-cl /fsanitize=thread`, `set TSAN_OPTIONS=...` | Clang 23.1's ThreadSanitizer page lists Android, Darwin, FreeBSD, Linux and NetBSD; no Windows | Clang 23.1 |
| same | use-after-return needs `ASAN_OPTIONS=detect_stack_use_after_return=1` | on by default on Linux in current run-times; GCC 16.2 and Clang 23.1 detected it without options | Clang 23.1; measured |
| same | fixed slowdown figures for rr, Massif, Cachegrind, Callgrind and others | not repeated: only figures the tools' own documentation gives are quoted | |

The other books were used only as topic lists; nothing checkable was taken from them.

## 6. Left open

- **Unconfirmed: none** stated as fact. Three places say explicitly that something is not
  established: GCC's `-fsanitize=hwaddress` on x86-64 (the manual contradicts itself), the exact
  pass set of Clang's `-Og`, and `malloc_context_size` under ASan (the reader is sent to `help=1`).
- Debugger and shell commands were verified against documentation only (section 2).
- Run-time option defaults come from LLVM's main branch on the day of writing; GCC ships its own
  copy of the run-time. The files tell the reader to confirm with `<TOOL>_OPTIONS=help=1`.

## 7. For the coordinator

- `THIRD-PARTY-NOTICES.md` / roadmap / changelog: new skill `cpp-debugging`; books and skill pack
  are listed in the skill's `NOTICE.md`.
- `eng/check-kit.sh` passes for this skill. On the last run it reported one problem in another
  skill's folder (`cpp-profiling-observability` had no `SKILL.md` yet).
- `references/sanitizers-memory.md` and `core-dumps-and-debug-info.md` point to
  `cpp-memory-allocators`, `cpp-lock-free-concurrency`, `cpp-compilers-codegen`, `cpp-testing`,
  `cpp-build-tooling` and `low-latency-hpc-engineering` by path; all exist. Nothing points to
  `cpp-profiling-observability`, `cpp-os-kernel-tuning` or `cpp-security-hardening`; a cross
  reference from the performance and security parts could be added once those exist.
- The existing short rr and GDB section in `advanced-cpp-engineering/references/debugging-sanitizers.md`
  was not edited; a pointer from it to this skill would help.
- The test directives are HTML comments in the reference files. They are harmless, but if the
  maintainer prefers the files without them they can be stripped; the runner is
  `scratchpad/c6/runx.js`.

## Final revision (2026-11-30)

Second, independent pass over `SKILL.md`, `NOTICE.md` and the eight reference files, read in full.
The three statements that section 6 left "not established" are now settled.

### Changes

| File | Was | Now | Source |
|---|---|---|---|
| `references/fuzzing.md` | section 3 contained leftover edit markers (`===`, `<<<`) and the same paragraph three times, which also split the results list | one results list (fuzzer run, planted defect, regression build), the dictionary paragraph once, then the dead-store paragraph | file read in full |
| `references/fuzzing.md` | `-timeout_exitcode` default 77 | 70; `-error_exitcode` 77 | `compiler-rt/lib/fuzzer/FuzzerFlags.def` (release/23.x); measured: Clang 23.1, a target slower than `-timeout=1` exited with 70. The 23.1 `LibFuzzer.html` page says 77 for both; the run contradicts it, and the file says so |
| `references/sanitizers-memory.md` | `malloc_context_size` "see `help=1`" | 30: ASan replaces the common default of 1 with `kDefaultMallocContextSize` | `compiler-rt/lib/asan/asan_stack.h` and `asan_flags.cpp`, release/23.x |
| `references/sanitizers-memory.md` | GCC `-fsanitize=hwaddress` on x86-64 "not established" (the manual contradicts itself) | the manual's two statements quoted, plus a measurement: GCC 16.2 compiles and links the option for x86-64, warns that `-mlam=u48` is incompatible and uses `-mlam=u57`, and the run-time stops with "FATAL: HWAddressSanitizer requires a kernel with tagged address ABI" (exit 99) on Compiler Explorer's machine; so it needs a LAM-capable CPU and kernel, not seen running | GCC 16.2 Instrumentation Options; three Compiler Explorer runs |
| `references/sanitizers-memory.md` | "C++26 changes the language rule" | "The C++26 draft changes ..." (`.claude/rules/cpp-standard.md`: C++26 is a draft) | kit rule |
| `references/gdb-and-rr.md` | Clang `-Og` "treat its exact pass set as unspecified" | Clang 23.1: the `-O1` optimisations plus `-fextend-variable-liveness` | releases.llvm.org/23.1.0 `CommandGuide/clang.html` |
| `references/lldb-windbg-visual-studio.md` | `/Zi`, `/DEBUG` and PDB handling said to be in `cpp-build-tooling/SKILL.md` (it is not there) | PDBs in this file's section 3; `/Zi`, `/Z7`, `/ZI` and CMake's MSVC debug-information settings in the two build-tooling reference files that hold them | the files themselves |
| `references/concurrency-debugging.md` | `pthread_setname_np` result ignored | checked and reported on `stderr` (`.claude/rules/error-handling.md`: no ignored failure) | kit rule |
| `references/sanitizers-ub-threads-realtime.md` | assertion-mode example used `std::size_t` without `<cstddef>` | header added (SF.10) | kit rule |
| `SKILL.md` | "Related skills" by bare name; performance pointer to `low-latency-hpc-engineering` only | every skill by path; adds `cpp-profiling-observability`, `cpp-security-hardening`, `cpp-os-kernel-tuning` (all exist now; section 7 of this log asked for them) | `eng/check-kit.sh` |

### Re-verified and found correct

- Clang 23.1 pages: ASan (static linking unsupported, leak detection on by default on Linux and
  opt-in on macOS, container-overflow false positives in partially instrumented binaries and
  `detect_container_overflow=0`), TSan ("Libc/libstdc++ static linking is not supported"), source-based
  coverage, LibFuzzer (Windows needs ASan; `trace-cmp` on by default with `-fsanitize=fuzzer`).
- GCC 16.2 manual: `-fsanitize=memtag-stack` (AArch64 with MTE), `-fhardened`, `-fprofile-update`,
  `-fsanitize=thread` and `leak` combinations.
- `_GLIBCXX_ASSERTIONS` implied without optimisation: GCC 15 release notes; measured on GCC 16.2 at
  `-O0` (defined) and `-O2` (not defined). The table here and `cpp-build-tooling` now say the same.
- Microsoft Learn "AddressSanitizer" (updated 2026-07): Visual Studio 2019 16.9, x86 and x64 only,
  incompatible with Edit and Continue, incremental linking and `/RTC`, works with every optimisation
  level and the static and dynamic CRTs.
- FACTS.md items in this skill: `vptr` outside Clang's `undefined`, no `-fsanitize=integer` on GCC, no
  `-fsanitize=gwp-asan`, the `-Wtsan` fence warning, GCC folding `x + 1 > x` at `-O0`,
  `_GLIBCXX_SANITIZE_VECTOR`, RTSan in Clang 20+, `std::stacktrace` with `-lstdc++exp` and absent from
  libc++ 23, `ldd` on untrusted files. All agree.

### Compiled on 2026-11-30 (Compiler Explorer, the skill's own runner `scratchpad/c6/runx.js`)

- `concurrency-debugging.md`, both programs: GCC 16.2, Clang 23.1 (libstdc++ and libc++), MSVC
  19.51, plus the lock-order and ThreadSanitizer runs: 14 runs, 0 failures.
- `sanitizers-ub-threads-realtime.md`, the assertion-mode program: 4 default configurations and 6
  assertion-mode runs, 0 failures.
- `method-and-triage.md`, the strict-aliasing program: 4 configurations and 8 runs (optimisation
  levels, `-fno-strict-aliasing`, TypeSanitizer, ASan+UBSan), 0 failures, same results as the table.
- Additional: the libFuzzer timeout run and the three HWASan runs quoted above.

### Open

None stated as fact without a source. Debugger and shell commands remain checked against the
manuals only, as section 2 says.

### Addendum (2026-11-30, coordinator)

`sanitizers-ub-threads-realtime.md`, hardened-library table: `_GLIBCXX_ASSERTIONS` is implied at `-O0`
since GCC 15 (GCC 15 release notes, as `cpp-build-tooling` and `cpp-security-hardening` state). The
version was missing here.
