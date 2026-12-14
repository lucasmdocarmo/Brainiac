# Log: cpp-security-hardening (new skill)

Written 2026-11-27 to 2026-11-30 by two agents in turn. Files: `kit/.claude/skills/cpp-security-hardening/SKILL.md`,
`NOTICE.md` and ten files under `references/`. This log records which files were inherited and
what was re-checked in them, what was written afresh, the sources fetched, what was compiled and
where, what could not be compiled, the errors found in the inputs, and what is left open.

## 1. Who wrote what

| File | Origin | Work done on 2026-11-30 |
|---|---|---|
| `references/memory-safety-bug-classes.md` | inherited (written and measured 2026-11-27 by the first agent, whose notes were not available) | every example recompiled and every test re-run; risky claims re-checked; corrections in section 3 below |
| `references/hardened-library-and-language.md` | inherited | the full 13-operation matrix re-measured on eight configurations; the code-generation table re-measured from assembly; corrections below |
| `references/compiler-linker-hardening.md` | inherited | flags, versions and the OpenSSF baseline re-checked; `readelf` results re-measured; corrections below |
| `references/input-handling.md` | inherited | every measurement re-run (late check, format strings, `<stdckdint.h>` availability, wiping); one correction |
| `references/crypto-and-randomness.md` | new | written, two programs |
| `references/supply-chain.md` | new | written, no C++ program (a CMake snippet, not executed) |
| `references/fuzzing-and-static-analysis.md` | new | written, one program plus analyzer measurements |
| `references/sandboxing-and-platform.md` | new | written, one program |
| `references/reverse-engineering-awareness.md` | new | written, one program plus `strings` and `nm` measurements |
| `references/security-review-checklist.md` | new | written, consistent with `kit/.claude/rules/security.md` item by item |
| `SKILL.md`, `NOTICE.md` | new | written |

The inherited files were in the kit already (built from the first agent's markdown with its
example files expanded); they were edited in place, keeping their structure.

## 2. How it was checked

- Pages were fetched with `curl` and read as text. The first agent's saved copies (about 150
  pages: GCC 16.2, Clang 23.1, libc++, libstdc++, microsoft/STL, Microsoft Learn, cppreference,
  eel.is, man7.org, docs.kernel.org, glibc, OpenSSF, OpenSSL, libsodium, BoringSSL, WG21 lists,
  tool repositories) were used for re-checking after confirming each page's title and version;
  about 35 further pages were fetched on 2026-11-30 (section 4).
- Examples were compiled and run through the Compiler Explorer API on four configurations:
  `gcc` GCC 16.2 (libstdc++ 16), `clang` Clang 23.1 (libstdc++ 15), `libcxx` Clang 23.1 with
  libc++ 23, `msvc` MSVC 19.51, with `-std=c++NN -Wall -Wextra -Wpedantic -Werror -pthread`
  (MSVC `/std:... /W4 /WX /permissive- /EHsc`). Each block's extra runs (sanitizers, hardening
  flags, arguments, expected output and exit status) are recorded as HTML comments above it and
  were executed by the same script.
- The final run extracted every block from the finished markdown files: **17 programs, 144
  compile-and-run executions, 0 failures** (memory-safety 2 programs / 44 runs,
  hardened-library 3 / 32, compiler-linker 1 / 8, input-handling 6 / 33, crypto 2 / 11,
  fuzzing-and-static-analysis 1 / 5, sandboxing 1 / 6, reverse-engineering 1 / 5).
- Further measurements not published as programs: the hardening matrix on eight configurations
  (104 runs), assembly of the automatic-initialisation and wiping experiments, the `vptr` check
  on pointer and reference casts, the Clang analyzer under five option sets, `readelf`, `strings`
  and `nm` output through Compiler Explorer's tools, MSVC behaviour of the late overflow check
  and of `std::format` with a run-time string, and trap-mode signed-overflow checking
  (`-fsanitize=signed-integer-overflow -fsanitize-trap=signed-integer-overflow`: `SIGILL` on
  GCC 16.2 and Clang 23.1), which `SKILL.md` section 1 cites.

## 3. Corrections to the inherited files

| File and place | Was | Is now | Settled by |
|---|---|---|---|
| memory-safety, section 1 table, type confusion | "UBSan `vptr` (Clang; polymorphic types only)" | `vptr` is part of GCC's `-fsanitize=undefined` and not of Clang 23.1's | GCC 16.2 manual, Program Instrumentation Options (`vptr` is a suboption of `undefined`); measured |
| memory-safety, section 2 results, `type` row | GCC `-fsanitize=undefined`: no report | the same, also with `-fsanitize=vptr` named; the same cast written with pointers is reported by GCC | measured (GCC 16.2, `-O0` and `-O1`) |
| memory-safety, section 3 | "checked by Clang's `vptr` check and by CFI, and by nothing on GCC 16.2" | GCC's check exists and covers "some conversions"; it reported the pointer form, not the reference form | GCC manual text; measurement above |
| memory-safety, sections 2 and 4 | MSan at `-O1` and the C++26 rows were claimed without a recorded run | test directives added and run: MSan `-O1` exits 1 with no report; `-std=c++26 -O2` prints `result 1` on GCC and Clang | measured |
| hardened-library, section 5 | "When the compiler can see that the callee only writes the buffer (`snprintf`) ... GCC dropped the `memset`; Clang kept it" | the reverse: Clang removed it as a dead store, GCC 16.2 kept it; the conclusion now says GCC keeps a clear of every buffer it cannot prove dead | assembly from GCC 16.2 and Clang 23.1, `-O2` with `-std=c++26` and with `-ftrivial-auto-var-init=zero` |
| hardened-library, section 2 | `*unique_ptr` null on libc++: "not stopped (also not in debug mode)"; the reason given only for fast mode | not stopped in fast, extensive or debug mode; the text now says the libc++ documentation puts the `non-null` category in extensive and debug | libc++ 23 "Hardening Modes" table; matrix measured on all four libc++ modes |
| hardened-library, section 7 | `-fsafe-buffer-usage-suggestions` presented without qualification | marked experimental | Clang 23.1 "C++ Safe Buffers" |
| compiler-linker, section 5 | the OpenSSF guide "leaves `-ftrivial-auto-var-init` to the project" | the guide (version of 2026-08-20) recommends, for production code, `-fno-delete-null-pointer-checks -fno-strict-overflow -fno-strict-aliasing -ftrivial-auto-var-init=zero`, plus `-fzero-call-used-regs=used-gpr` on x86-64 and AArch64, `-Wtrampolines -fzero-init-padding-bits=all` on GCC, `-fPIC -shared` for libraries; a cost note added (the guide on `-fno-strict-overflow`, the GCC manual on `-fstrict-aliasing` at `-O2`) | OpenSSF guide, table of additional options; GCC 16.2 manual |
| compiler-linker, section 6 | the `-fharden-*` options are "for devices where an attacker can glitch the hardware" | what the options do, from the manual; the unsourced purpose removed | GCC 16.2 manual |
| compiler-linker, section 3 | `-fsanitize=kcfi` "meant for kernels" | "designed for low-level system software such as operating-system kernels", needs no LTO | Clang 23.1 "Control Flow Integrity" |
| input-handling, header | "The eight programs" | "The six programs" (the file has six) | count of blocks |
| all four, header | "Checked on 2026-11-27" | adds "examples re-run and claims re-checked on 2026-11-30" | this review |

Re-checked and found correct (no change): `_FORTIFY_SOURCE` levels and versions
(`feature_test_macros(7)`: level 3 needs GCC 12 or Clang 9 and glibc 2.33; OpenSSF agrees); the
`-fhardened` list, its glibc-2.35 fallback and its `-O0` warning (manual and measured); GCC and
Clang stack-protector heuristics; `-fstack-clash-protection` text; `-fzero-call-used-regs` default
and Clang targets; `-fstrict-flex-arrays=3` versions; the kernel CET document (user IBT not
supported, `user_shstk`, `x86_Thread_features`); the glibc tunable `glibc.cpu.x86_shstk` and its
values on, off, permissive (glibc manual, Hardware Capability Tunables); AArch64
`-mbranch-protection` values; CFI requirements and driver errors (measured), Dromaeo figure,
cross-DSO status; SafeStack and ShadowCallStack statements; GNU ld options and "Lazy binding is
the default"; `randomize_va_space`; execstack options; every `readelf` result (re-measured);
every MSVC option row; `checksec` 3.2.0 (2026-06-17) and its syntax; libstdc++ macro texts
(including `_GLIBCXX_SANITIZE_VECTOR`); libc++ modes, ABI options, experimental assertion
semantics; microsoft/STL hardening state; P3471R4's 0.3% sentence; the OpenSSF 6% sentence;
cppreference rows for P2795R5 (GCC 16, no Clang) and P3471R4 (libstdc++ 15 partial, MSVC 19.44
and 19.50 partial); GCC's `-ftrivial-auto-var-init` text (0xFE pattern, C++26 default, padding);
attribute cross-warnings (measured); `-Wlifetime-safety` release note and the measured warnings;
`-Wdangling` group members; `-fbounds-safety` "not available for users yet"; GCC 16 `counted_by`
for pointers; GSL 5.0.1 (2026-09-22) and its documented behaviour; every WG21 paper number, title
and date in section 9 (P3589R3, P3081R2, P4222R3, P4416R0, P4418R0, P4417R0, P3984R0, P3586R0,
P4415R0, P3390R0); `<stdckdint.h>` synopsis and measured availability (GCC 16.2 `-std=c++26` yes,
`-std=c++23` no; Clang 23.1 with libstdc++ 15 the same; with libc++ 23 in C++23 and C++26; MSVC
19.51 C1083); late-check results including MSVC `/O2`; format-string results on three compilers;
`openat2` (5.6); `CRYPTO_memcmp` and `sodium_memcmp` texts; `explicit_bzero` man page; dead-store
removal of `memset` and survival of `explicit_bzero` (assembly); `memset_explicit` in glibc 2.43
(NEWS) and absent on Compiler Explorer's glibc (measured); `MADV_DONTDUMP` (3.4, precedence over
`coredump_filter`), `MADV_WIPEONFORK` (4.14), `memfd_secret` (5.14, default since 6.5);
`PR_SET_DUMPABLE` and `PTRACE_ATTACH`; `mlock` suspend warning; `sodium_malloc` and
`sodium_munlock`; `VirtualLock` working-set limit.

## 4. Sources fetched for the new files

- **crypto-and-randomness.md**: OpenSSL release strategy (openssl-library.org), `NEWS.md` of
  the `openssl-4.0` branch, GitHub release list; OpenSSL 4.0 pages `ossl-guide-tls-client-block`,
  `ossl-guide-libcrypto-introduction`, `SSL_CTX_get_verify_mode`, `EVP_aes_128_gcm`,
  `EVP_EncryptInit`, `EVP_KDF`, `SSL_get_error`, `SSL_CTX_load_verify_locations`,
  `openssl-speed`; master pages `RAND_bytes`, `SSL_CTX_set_verify`, `SSL_set1_host`,
  `SSL_CTX_set_min_proto_version`, `OPENSSL_cleanse`, `CRYPTO_memcmp`; BoringSSL README;
  libsodium "Usage", "Generating random data", AEAD (limits), "Helpers", secure memory,
  password hashing, key derivation, releases; `getrandom(2)`, `getentropy(3)`, `random(7)`;
  Microsoft Learn `BCryptGenRandom`, `ProcessPrng`; cppreference `std::random_device`.
- **supply-chain.md**: CMake 4.5.1 `install()`; spdx.dev specifications page and SPDX 3.0.1;
  CycloneDX specification overview; OSV-Scanner overview and supported lockfiles; Syft README
  and releases; Sigstore "Signing Blobs" and "Verifying"; SLSA v1.1 levels page (retired), v1.2
  "About" and "Build Track: Basics"; reproducible-builds.org `SOURCE_DATE_EPOCH`, "Build path",
  "Tools"; GCC 16.2 warning options (`-Wdate-time`), code generation options
  (`-frecord-gcc-switches`), environment variables.
- **fuzzing-and-static-analysis.md**: Clang 23.1 analyzer "Available Checkers", scan-build and
  CodeChecker, CTU, taint configuration; GCC 16.2 static analyzer options and GCC 16 release
  notes; Microsoft Learn `/analyze`; CodeQL supported languages, CLI `database create` and
  `database analyze`, terms and conditions, releases; CBMC README, manual, releases; Frama-C home,
  plugins and Frama-Clang pages.
- **sandboxing-and-platform.md**: `seccomp(2)`, `PR_SET_NO_NEW_PRIVS(2const)`,
  `capabilities(7)`, `namespaces(7)`, `landlock(7)`, `io_uring_enter(2)`; kernel documentation
  (docs.kernel.org, 7.4.0-rc4 build): Landlock, seccomp, No New Privileges, Yama, mseal, Spectre
  side channels, kernel parameters (`spectre_v2_user`, `spec_store_bypass_disable`),
  `sysctl/kernel`, `sysctl/vm`; glibc NEWS (2.43 `mseal`); webassembly.org security; Wasmtime
  security page, CLI options, C API headers (`wasmtime/config.h`, `wasmtime/store.h`, directory
  listing for `wasmtime.hh`), releases; wasi.dev; wasi-sdk and emsdk releases; libseccomp
  README.
- **reverse-engineering-awareness.md**: GCC 16.2 C++ dialect options (`-fno-rtti`), code
  generation options (`-fvisibility`, `-frecord-gcc-switches`), overall options
  (`-ffile-prefix-map`); `strings(1)`, `strip(1)`; Microsoft Learn `/GR`, `/PDBALTPATH`;
  reproducible-builds.org "Build path".
- **security-review-checklist.md**: the kit's rules and the reference files it points to.

## 5. What could not be compiled or run, and why

- The OpenSSL program was built against OpenSSL 1.1.1g, the newest OpenSSL among Compiler
  Explorer's libraries; every call was checked in the OpenSSL 4.0 or master documentation, and
  the text names the calls whose newer forms differ (`EVP_EncryptInit_ex2`, explicit fetching).
  No OpenSSL library is offered for MSVC there, so that program was built on GCC and Clang only.
  libsodium is not offered at all: its functions are described from its documentation, with no
  code.
- The sandbox program runs its Linux branch on GCC and Clang only; MSVC builds the fallback.
  Under ASan, LeakSanitizer fails after the Landlock ruleset (it cannot read `/proc`); the
  sanitizer runs use `ASAN_OPTIONS=detect_leaks=0`, and the file says so.
- The CMake `install(SBOM)` snippet, and every shell command (`osv-scanner`, `syft`, `cosign`,
  `openssl speed`, `strace`, `readelf` and `dumpbin` usage, `checksec`), were checked against the
  tools' documentation and not executed.
- GCC's analyzer was run on a C version of the taint example and reported nothing, with and
  without `-fanalyzer-checker=taint`; since its manual limits it to C and the cause was not
  established, the skill makes no claim about its taint results.
- AArch64 branch protection, Arm MTE, Windows sandboxing and macOS were not measured.

## 6. Errors found in the inputs

Skill pack (`low-level-dev-skills`):

- `runtimes/sanitizers`: `clang -fsanitize=gwp-asan` does not exist (GWP-ASan comes with the
  allocator); `gcc -fsanitize=undefined,integer` uses a Clang-only group.
- `runtimes/binary-hardening` and its `references/hardening-flags.md`: `_FORTIFY_SOURCE=3`
  given as "Clang ≥12" (the man page and the OpenSSF guide cited there say Clang 9);
  `cfi-derived-cast` described as a derived-to-base check (it checks base-to-derived casts);
  `checksec --file=` is the syntax of the old shell versions (the 3.x README uses
  `checksec file`); `-Wl,-z,nodump` listed as hardening (GNU ld: it only marks the object as not
  dumpable by `dldump`).
- `security/kernel-security`: `randomize_va_space` presented as the KASLR check (the kernel's
  sysctl documentation describes it as process address-space randomisation); a check order that
  puts seccomp last (the kernel's seccomp documentation evaluates filters at system-call entry);
  C code inside a `bash` block.
- `security/reverse-engineering`: `checksec --file=` (as above).
- `runtimes/fuzzing`: "Never call `abort()`" in a target (aborting on a violated property is how
  a target reports it); "non-zero means discard input" (the LLVM 23.1 libFuzzer documentation:
  "Values other than 0 and -1 are reserved for future use").
- `runtimes/wasm-emscripten`: `-s USE_PTHREADS=1`; Emscripten's settings reference says it is no
  longer needed and to use `-pthread`.

Books:

- *Safe C++: Fixing Memory Safety Issues* (Spuler): says signed and unsigned overflow behave
  "well-defined in practice" and recommends checking for overflow after the operation; signed
  overflow is undefined and GCC and Clang deleted such a check at `-O2` (measured in
  `input-handling.md` section 2); unsigned wrap-around is defined, not undefined. Recommends
  `memset` before `free` and at the end of destructors; both are dead stores that compilers remove
  (measured). Suggests marking freed blocks with a magic value and reading it back to detect double
  frees, which reads freed memory. Suggests `-L/usr/lib/debug` or `LD_LIBRARY_PATH=/usr/lib/debug`
  to use a libstdc++ "with the symbolic information retained"; that directory is the global
  directory for separate debug files (GDB manual, "Separate Debug Files"), not a library path. Recommends `-fanalyzer` for C++
  without its C-only limitation.
- *100 C++ Mistakes and How to Avoid Them* (Yonts), mistake 93: presents setting a pointer to null
  after `delete` as the fix for use after free; it does not reach other copies of the pointer, and
  dereferencing null is itself undefined behaviour (`memory-safety-bug-classes.md` section 5).
  Mistake 39: calls writing an `int` through `reinterpret_cast<const char*>` assumption-free; the
  bytes are in the machine's byte order.
- *Mastering C++ Pointers* (Alheraki): says smart pointers "prevent dangling pointers" and set
  pointers to null after deallocation; raw pointers and references obtained from them still
  dangle. The simulated vtable calls member functions through pointers to members converted
  with `reinterpret_cast` to another type, which is undefined behaviour.

## 7. Left open

- Nothing is marked unconfirmed. Statements that could not be sourced were removed: the purpose
  of GCC's `-fharden-*` options, and a reference to Authenticode in the supply-chain file.
- Observation for the maintainer: libc++ 23 documents null checks in its extensive and debug
  modes, yet `*unique_ptr` on a null pointer was not stopped in any mode (measured). The skill
  reports the measurement; it may be worth a look at a later libc++ release.

## 8. For the coordinator (root files)

- `docs/roadmap.md`, `README.md`, `CHANGELOG.md`, `braniac-cpp.json` and `plugin.json`: a new
  skill, `cpp-security-hardening`.
- `THIRD-PARTY-NOTICES.md`: the skill pack `low-level-dev-skills` (MIT) was consulted as a topic
  checklist for this skill (folders listed in its `NOTICE.md`); no text or code was copied.
- `bash eng/check-kit.sh` passes with this skill in place; no exception is needed.

## Final revision (2026-11-30)

A second, independent pass over `SKILL.md`, `NOTICE.md` and the ten reference files, read start to
end, with extra weight on flag names, the versions that introduced them and the OpenSSF guide.

### Changes

| File and place | Was | Is now | Source |
|---|---|---|---|
| `SKILL.md`, "Library and language" | `_GLIBCXX_ASSERTIONS` "defined by default only without optimisation" | "from GCC 15 defined by default only without optimisation" | GCC 15 release notes ("Debug assertions are now enabled by default for unoptimized builds"); libstdc++ manual, "Macros" |
| `hardened-library-and-language.md`, section 1 table | the same default without a version | "GCC 15 and later, earlier releases leave it undefined" | the same |
| `hardened-library-and-language.md`, section 2 | `*unique_ptr` not stopped by any libc++ mode, reported as an observation (section 7 of this log left it open) | explained from the source: libc++ 23's `unique_ptr::operator*` contains no assertion; the only check in `<__memory/unique_ptr.h>` is the bounds check of `unique_ptr<T[]>::operator[]` under the bounded ABI option | `libcxx/include/__memory/unique_ptr.h`, branch `release/23.x` (llvm-project) |
| `compiler-linker-hardening.md`, section 9 | `-fzero-call-used-regs`: OpenSSF "can impact performance" only | adds the guide's figures for `used-gpr`: under 1% on most workloads (citing the Linux kernel), image growth under 1% on x86-64 and about 5% on arm64 | OpenSSF guide (2026-08-20), `-fzero-call-used-regs` "Performance implications" |
| `memory-safety-bug-classes.md`, section 6 | costs "in `compiler-linker-hardening.md` section 8 and `hardened-library-and-language.md` section 2" (those are the binary checks and the matrix) | section 9 and section 3, where the costs are | the files' own headings |
| `input-handling.md`, secret-pages program | `munmap(base_, length_);` with the result ignored; `sysconf(_SC_PAGESIZE)` cast to `size_t` without checking for -1 | the `munmap` result is kept and checked by an `assert` placed after the call (a failure is a bug a destructor cannot report: `munmap(2)` lists `EINVAL` and `ENOMEM`, neither possible for the whole mapping), `static_cast<void>` keeps `NDEBUG` builds warning-free; a page size of -1 or 0 makes `create` return nothing | `.claude/rules/error-handling.md`; `munmap(2)`/`mmap(2)`, `sysconf(3)` |
| `sandboxing-and-platform.md`, program | four `close(...)` results ignored | each checked: `can_open` returns the `close` result, `confine_files_to` folds both closes into its result, `main` returns 5 if closing the unexpected socket fails | `.claude/rules/error-handling.md` |
| `sandboxing-and-platform.md`, program and text | the ruleset handled file-system rights up to ABI 5 and the comment said "every file-system right this kernel and these headers know" | adds `LANDLOCK_ACCESS_FS_RESOLVE_UNIX` for ABI 9 (Linux 7.1) under `#if defined`; the text says ABI 7 and 8 add `landlock_restrict_self` flags, not rights, and ABI 9 adds that right | landlock(7), Linux man-pages 6.19 (VERSIONS table) |
| `fuzzing-and-static-analysis.md`, section 3 | CodeQL "C and C++ up to C++23" | adds that its table marks C23 and C++23 support as beta | CodeQL "Supported languages and frameworks" |
| `SKILL.md`, "Related skills" | skills named without paths | each as `.claude/skills/<name>/SKILL.md` | `REVISE.md` item 6 |

### Re-verified and found correct (no change)

- OpenSSF "Compiler Options Hardening Guide for C and C++" (dated 2026-08-20): the recommended line
  word for word and in order; the table of additions (GCC: `-Wtrampolines
  -fzero-init-padding-bits=all`; executables `-fPIE -pie`; libraries `-fPIC -shared`; x86-64
  `-fcf-protection=full -fzero-call-used-regs=used-gpr`; AArch64 `-mbranch-protection=standard
  -fzero-call-used-regs=used-gpr`; production `-fno-delete-null-pointer-checks -fno-strict-overflow
  -fno-strict-aliasing -ftrivial-auto-var-init=zero`); `_FORTIFY_SOURCE` 1 and 2 "~0.1%", level 3
  "potential to impact performance in some rare cases"; `_GLIBCXX_ASSERTIONS` "Slowdowns of up to 6%
  have been reported"; `-fcf-protection` "typically mild due to hardware assistance";
  `-fstack-clash-protection` no adverse impact below the guard gap; `-fno-strict-overflow` prevents
  some optimisations; `_FORTIFY_SOURCE=3` GCC 12 and Clang 9; `-fstrict-flex-arrays=3` GCC 13 and
  Clang 16; PIE negligible on 64-bit, 5-10% on 32-bit x86.
- `feature_test_macros(7)` (man-pages 6.19): level 3 needs GCC 12 or Clang 9 with glibc 2.33.
- GCC 16.2 manual: `-ftrivial-auto-var-init` (0xFE pattern, C++26 zero default without padding),
  `-fsemantic-interposition`; GCC 16 release notes (`counted_by` for pointers, the analyzer "not
  likely to be usable on production C++ code"; reflection behind `-freflection`); GCC 16.2 static
  analyzer page ("only suitable for use on C code").
- Clang 23.1: CFI (under 1% on Dromaeo with Chromium, LTO and `-fvisibility=`, cross-DSO "unstable
  ABI", trap by default, `kcfi`); ShadowCallStack (AArch64, RISC-V and Hexagon; AArch64 "production
  ready"); command-line reference (`-fzero-call-used-regs` on AArch64, RISC-V and x86; no
  `-fhardened`; no `-fbounds-safety`); BoundsSafety ("not available for users yet"); release notes
  (`-Wlifetime-safety` added in 23, absent from the 22.1 and 21.1 notes).
- libc++ 23 "Hardening Modes" (fast mode text, `non-null` category outside fast mode, bounded
  iterators need ABI options, default `none`, the four assertion semantics, experimental, not in
  C++03); microsoft/STL wiki "STL Hardening" (off by default, intended to be on by default later,
  fast-fail termination); P3471R4 (Google: "as low as 0.3%", "hundreds of millions of lines",
  "over 1000 bugs"; the list of hardened preconditions); cppreference C++26 support (hardening:
  libstdc++ 15 partial, MSVC 19.44 and 19.50 partial, no libc++ entry; P2795R5 GCC 16 only;
  `<stdckdint.h>` libstdc++); eel.is `[stdckdint.h.syn]` (global function templates).
- WG21 2026 paper list: P3589R3 (2026-07-21), P3984R0 (2026-02-23), P4222R3, P4416R0, P4418R0,
  P4417R0 and P4415R0 (all 2026-10-23); no P3390 or P3081 revision in 2026.
- Microsoft Learn: C4251, `/CETCOMPAT` (Visual Studio 2019 and later, x64 only; no source found for
  a default change), `ProcessPrng` (always `TRUE`, Windows 8).
- Release data: checksec 3.2.0 (17 June 2026), GSL 5.0.1 (22 September), CBMC 6.11.0 (21 August),
  Frama-C 34.0 beta (2026-11-13), Syft v1.57.2 (16 November 2026), wasi-sdk 34 (25 August), emsdk
  7.0.1 (21 November 2026), libsodium 1.0.22 (9 April 2026), OpenSSL 4.0.0 (14 April 2026), 4.0.3
  (29 September, most severe CVE High), 4.0.4 under development with twelve CVEs (`NEWS.md` of
  `openssl-4.0`), OpenSSL support dates (4.1 to 2027-11-23, 4.0 to 2027-05-14, 3.5 LTS to
  2030-04-08, LTS every April of odd years); OpenSSL 4.0.0's removals (SSLv3, SSLv2 Client Hello,
  engines, fixed-version methods, custom `EVP_CIPHER`/`EVP_MD` methods, opaque `ASN1_STRING`).
- libsodium AEAD limits (AES256-GCM: 2^32 messages with random nonces; XChaCha20-Poly1305: "No
  practical limits"); glibc `NEWS` (2.43: `memset_explicit`, `mseal`); `memfd_secret(2)` (5.14,
  default since 6.5, "inaccessible to anybody else - kernel included", "no 100% guarantee");
  CMake 4.5 `install(SBOM)` (added in 4.5, SPDX 3.0.1 JSON-LD only, `LINK_ONLY` limitation).
- `FACTS.md` items used here agree: Clang 23.1 `undefined` without `vptr`, no
  `-fsanitize=gwp-asan`, GCC has no `integer` group, `GNU_RELRO` in `readelf -l`, never `ldd` on
  untrusted binaries, `kernel.io_uring_disabled` values.

### Compiled and run

- All 17 programs with the skill's own directive runner (`c10/v2/runx2.js`, copied to
  `final-rev-4/`): the default configurations (GCC 16.2, Clang 23.1 with libstdc++, Clang with
  libc++, MSVC 19.51, every program executed, MSVC included) plus every `<!-- test: ... -->` run
  (sanitizers, fortify, stack protector, hardened libraries, CFI, MSan, Landlock and seccomp):
  144 runs, 0 failures (one request of the secret-pages program got no response from the service and passed when repeated). The Landlock and seccomp program printed `landlock_abi=8` and the same results as before.
- The two changed programs again with `-DNDEBUG` (`/DNDEBUG`): both compile with the full warning set and run on GCC, Clang and MSVC (MSVC builds the non-Linux branches).

### Left open

Nothing is marked unconfirmed. Section 7's observation on libc++ and `*unique_ptr` is closed (the
source has no check there).

For the coordinator: `kit/.claude/skills/cpp-debugging/references/sanitizers-ub-threads-realtime.md`
(table near line 513) says `_GLIBCXX_ASSERTIONS` is "implied at `-O0`" without the version; that
holds from GCC 15 (the build-tooling skill already says so).
