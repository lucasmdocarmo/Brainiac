---
name: cpp-security-hardening
description: Security hardening for C++ services and libraries, with the latency cost of each measure stated - the memory-safety bug classes (spatial, temporal, type confusion, uninitialised, integer) with a measured program per class and the tool or mitigation that stops each; hardened standard libraries (libstdc++ assertions, libc++ hardening modes, MSVC STL hardening) with a measured matrix of what they stop, C++26 library hardening, erroneous behaviour for uninitialised reads and its cost on large buffers, Clang lifetime and unsafe-buffer diagnostics, -fbounds-safety status, the GSL, and the status of profiles proposals; every compiler and linker hardening option for GCC, Clang and MSVC (_FORTIFY_SOURCE, stack protector, stack clash, CET, branch protection, CFI, RELRO, -fhardened, the OpenSSF baseline) with how to verify a shipped binary; input handling at trust boundaries (parsers, checked arithmetic, format strings, paths, deserialisation, constant-time comparison, secrets in memory); cryptography and TLS as a consumer of OpenSSL, BoringSSL and libsodium, and randomness; supply chain (SBOMs, scanning, reproducible builds, signing); fuzzing and static analysis as security strategy, formal tools in outline; sandboxing with seccomp, Landlock, capabilities and WebAssembly; what a shipped binary reveals; and a security review checklist. Use when hardening a build, reviewing a change that touches external input, secrets, cryptography or privileges, choosing or verifying mitigations, setting up security analysis, sandboxing a process, preparing a release artefact, or deciding whether a security check may stay on a hot path.
---

# Security hardening for C++, with the cost on the hot path

This skill is for making a C++ program hard to exploit and for proving it: which defects
attackers use, which layer stops which defect, what each layer costs on a latency-critical path,
and how to check the binary that ships. Its position is that a security check stays unless a
measurement shows its cost on the path that matters, and that the answer to a measured cost is to
make the check provable or move it, not to delete it.

Every statement was checked on 2026-11-27 and 2026-11-30 against primary sources: the GCC 16.2
and Clang 23.1 manuals, libc++ 23 and libstdc++ documentation, the microsoft/STL wiki, Microsoft
Learn, cppreference and the C++ working draft, the WG21 paper lists, the Linux man-pages 6.19 and
kernel documentation, glibc's manual and NEWS, the OpenSSF compiler hardening guide, the OpenSSL,
BoringSSL and libsodium documentation, and each tool's own documentation and repository; each
reference file lists its sources. Seventeen example programs are complete. They were compiled
without warnings on GCC 16.2 and Clang 23.1 (with libstdc++ and with libc++) and, where portable,
MSVC 19.51, and run; the security behaviour they demonstrate (sanitizer reports, fortify and
stack-protector aborts, hardened-library traps, CFI traps, analyzer warnings, sandbox denials)
was measured on Compiler Explorer and is quoted with its configuration. What could not be compiled
or run is marked next to it. Shell commands were checked against their manuals and not executed.

Sanitizer mechanics and fuzz-target writing belong to `.claude/skills/cpp-debugging/SKILL.md`;
this skill points there instead of repeating it. Find the standard the target builds with first
(`.claude/skills/cpp-standards/SKILL.md`): a tag such as (C++20) means the feature does not exist
below that standard, and C++26 is a draft (`.claude/rules/cpp/cpp-standard.md`).

## Reference files

| File | Read it for |
|---|---|
| `references/memory-safety-bug-classes.md` | the five bug classes; one program with a planted defect of each, run under no protection, test-time tools and production mitigations on three compilers; why the optimiser hides uninitialised reads from MSan; where each class comes from in modern C++ |
| `references/hardened-library-and-language.md` | libstdc++, libc++ and MSVC STL hardening compared; a measured matrix of what each stops; cost and how to keep checks off the hot path; C++26 library hardening and contracts semantics in libc++; `-ftrivial-auto-var-init`, C++26 erroneous behaviour and `[[indeterminate]]` with the measured cost on large buffers; lifetime diagnostics and annotations; `-Wunsafe-buffer-usage`, `-fbounds-safety`; the GSL; profiles and "Safe C++" status from the paper lists |
| `references/compiler-linker-hardening.md` | what each mitigation breaks in an exploit; `_FORTIFY_SOURCE`, stack protectors, stack clash, `-ftrivial-auto-var-init`, `-fzero-call-used-regs`, `-fstrict-flex-arrays`; CET, branch protection, Clang CFI, SafeStack, ShadowCallStack; RELRO, `-z now`, PIE and ASLR, executable stacks; `-fhardened` and the OpenSSF baseline; speculative-execution options; MSVC options; verifying an ELF binary; cost per option and how to measure it |
| `references/input-handling.md` | parser rules and a complete bounds-safe decoder; checked arithmetic (`__builtin_*_overflow`, `<stdckdint.h>`, `std::in_range`) and why a late check is deleted; format strings; paths and `openat2`; deserialisation; constant-time comparison; secrets in memory (wiping, locked pages, `MADV_DONTDUMP`, `MADV_WIPEONFORK`) |
| `references/crypto-and-randomness.md` | rules for a cryptography consumer; OpenSSL, BoringSSL and libsodium state and fit; a TLS client set-up that verifies and an AEAD that releases nothing unauthenticated; nonces; password hashing and key derivation; randomness sources and modulo bias; cost on the hot path |
| `references/supply-chain.md` | the links of a C++ supply chain; vulnerability scanning (OSV-Scanner, SBOM-based); SPDX, CycloneDX and CMake 4.5 `install(SBOM)`; reproducible builds; signing and SLSA provenance in outline; a release checklist |
| `references/fuzzing-and-static-analysis.md` | ranking the attack surface; fuzzing with security oracles and properties; static analysis layers for security with a measured taint example; CBMC and Frama-C in outline; a CI layout |
| `references/sandboxing-and-platform.md` | the start-up, drop, restrict, accept order; `no_new_privs`, capabilities, namespaces, seccomp-bpf and Landlock with a complete program; what a seccomp filter does not see; speculation mitigations that follow a filter; WebAssembly as an in-process sandbox; kernel settings that user space meets |
| `references/reverse-engineering-awareness.md` | what strings, symbols, RTTI names, assertions, paths and debug information reveal, measured on a release build; stripping, visibility, `-fno-rtti`, `-ffile-prefix-map`; why obfuscation is not a control |
| `references/security-review-checklist.md` | the review checklist for a C++ change, ordered like `.claude/rules/cpp/security.md`, with patterns that are findings anywhere and the hot-path additions |

Related kit content: the always-loaded rules in `.claude/rules/cpp/security.md`; the flag table for
build files in `.claude/skills/cpp-build-tooling/references/warnings-hardening-sanitizers.md` and
dependency pinning in `.claude/skills/cpp-build-tooling/references/dependencies.md`; sanitizers
in `.claude/skills/cpp-debugging/references/sanitizers-memory.md` and
`.claude/skills/cpp-debugging/references/sanitizers-ub-threads-realtime.md`; fuzzing in
`.claude/skills/cpp-debugging/references/fuzzing.md`; release-binary checks and linking in
`.claude/skills/cpp-compilers-codegen/references/binaries-and-linking.md`; secrets kept in locked
memory and allocators that cooperate with sanitizers in `.claude/skills/cpp-memory-allocators/SKILL.md`.

## 1. Which layer stops which defect

| Class | Found in test by | Limited in production by | Not stopped by |
|---|---|---|---|
| spatial (overflow, over-read) | ASan; library hardening; `-Wunsafe-buffer-usage` | library hardening, `_FORTIFY_SOURCE` (libc calls with known sizes), stack protector (linear stack overruns) | library hardening and `_FORTIFY_SOURCE`, for a raw-pointer loop; the stack protector, for heap overflows and writes that skip the guard |
| temporal (use after free, after scope, after reallocation) | ASan; Clang `-Wdangling` with `[[clang::lifetimebound]]`; `-Wlifetime-safety` | allocator-level sampling (GWP-ASan) or hardware tagging (MTE) | every compiler and library flag in this skill |
| type confusion | the `vptr` check (in GCC's `undefined`, named explicitly on Clang); TypeSanitizer (experimental) | Clang CFI with LTO; Control Flow Guard, IBT, BTI for indirect calls | anything, for non-polymorphic types |
| uninitialised read | MSan (whole program instrumented), Valgrind, warnings | `-ftrivial-auto-var-init`, C++26 erroneous behaviour (GCC 16) | the optimiser may resolve the read before any tool sees it |
| integer (wrap, overflow, narrowing) | UBSan; `-Wconversion` | for signed overflow only, UBSan in trap mode (`-fsanitize=signed-integer-overflow -fsanitize-trap=signed-integer-overflow`), at a cost to measure | any flag, for an unsigned size computation that wraps: it is defined behaviour, so the check has to be in the code |

Two consequences shape every decision below. A test-time tool sees only the paths the tests run.
A production mitigation acts everywhere but turns only some defects into a clean stop. So the
defence is code shaped so that defects cannot be written (views, checked arithmetic, validated
types), tests and fuzzing under sanitizers, and production mitigations as the last layer.

## 2. Decide in this order

1. **Map the trust boundaries.** Every place where bytes from outside the process are
   interpreted; rank them by exposure and complexity
   (`references/fuzzing-and-static-analysis.md` section 1).
2. **Make the boundary code safe by construction**: one cursor and one bounds check per decoder,
   checked size arithmetic, validated result types, no overlays, no unbounded work
   (`references/input-handling.md`).
3. **Turn on the cheap production layers** as a repo decision: library hardening, the stack
   protector, `_FORTIFY_SOURCE`, PIE, full RELRO, non-executable stack, CET or branch protection
   (`references/compiler-linker-hardening.md`), then measure the hot path with them on.
4. **Prove it in CI**: sanitizer test runs, fuzz targets with properties, static analysis with the
   security checkers, and the binary checks on the artefact that ships.
5. **Limit the blast radius**: drop privileges and sandbox after start-up
   (`references/sandboxing-and-platform.md`).
6. **Keep the chain honest**: pinned and scanned dependencies, reproducible builds, signed
   artefacts (`references/supply-chain.md`).

## 3. Rules

### Code at the boundary

- **Validate where bytes enter and pass validated types onward.** No function past the boundary
  takes a pointer and a separate length from input.
- **Compare lengths with what remains**: `count > remaining`, never `offset + count > size`.
- **Check arithmetic before it happens.** A check after a signed addition was deleted by GCC
  16.2 and Clang 23.1 at `-O2` (measured). Use `__builtin_*_overflow`, `ckd_*` from
  `<stdckdint.h>` (C++26; which compilers have it is measured in `references/input-handling.md`)
  or the division test, and `std::in_range` for narrowing (C++20).
- **Format strings are literals.** `std::format` rejects a non-constant format at compile time;
  `printf(text)` compiles silently on GCC unless `-Wformat=2 -Werror=format-security` is on.
- **Paths from input are refused if absolute and checked by component**; where others can write
  the directory, use `openat2` with `RESOLVE_BENEATH` (Linux 5.6).
- **Bound the work per message.** Rejecting a hostile message must not cost more than accepting
  a good one.

### Library and language

- **Turn on the standard library's production hardening**: `-D_GLIBCXX_ASSERTIONS` (libstdc++;
  from GCC 15 defined by default only without optimisation), `_LIBCPP_HARDENING_MODE_FAST` (libc++),
  `/D_MSVC_STL_HARDENING=1` (MSVC STL, off by default in 19.51). Same value in every translation
  unit.
- **Index through the container or view.** The checks live in `operator[]`, `front`, `first`,
  `subspan`; `data()` arithmetic and manual iterator arithmetic are unchecked in every production
  mode (measured on all three libraries).
- **Annotate view-returning accessors with `[[clang::lifetimebound]]`** behind a macro, and build
  with Clang in CI for `-Wdangling` even when shipping with GCC or MSVC.
- **Initialise where you declare.** `-ftrivial-auto-var-init=zero` and C++26 erroneous behaviour
  limit the damage of a missed initialiser; on GCC neither makes the code mean what
  `int x = 0;` means (measured).
- **Plan around what is in the C++26 draft** (library hardening, erroneous behaviour,
  contracts), not around profiles: they are proposals with no date.

### Build and binary

- **Hardening flags are the repo's decision** (`.claude/rules/cpp/security.md`): propose, measure,
  then change the release preset; never add or remove them as a side effect.
- **Verify the artefact, not the build file**: `readelf -h`, `-l`, `-d`, `-n` on the shipped
  binary in CI, `dumpbin /headers /loadconfig` on Windows. One object without a CET note clears
  the property for the whole output.
- **Use `-z now`** on latency-critical processes: it moves symbol resolution from the first call
  on the hot path to start-up, and completes RELRO.
- **Clang CFI needs LTO and `-fvisibility=`**; budget the build time, and keep cross-DSO mode
  (experimental, unstable ABI) out of production.
- **Ship stripped binaries with build IDs; archive the debug data.** Nothing in the binary is a
  secret.

### Cryptography and secrets

- **No primitive or protocol of your own; the highest-level API of a maintained library.**
- **TLS clients verify the peer and the host name and set a minimum version**; there is no
  switch that disables verification in a shipped build.
- **AEAD nonces never repeat under one key; unauthenticated plaintext is never released.**
- **Secrets are compared with the library's constant-time function, wiped with a function the
  optimiser keeps, and kept out of `std::string`, logs and core dumps.**
- **Randomness for security comes from the operating system or the crypto library**, never
  from `<random>`, and a generator failure stops the operation.

### Analysis and privilege

- **Fuzz every decoder of external bytes** with ASan, UBSan and library hardening as the oracle,
  and with properties (round trip, agreement with a reference), not only "no crash".
- **Security checkers are opt-in**: name the taint and bounds checkers of the Clang analyzer
  explicitly (a default run missed the measured defect).
- **Acquire, drop, restrict, then accept input.** `no_new_privs`, the fewest capabilities,
  Landlock for files, a seccomp allow-list that checks the architecture and covers io_uring.

## 4. The hot path

What the measures cost and where (sources and measurements in the reference files):

| Measure | Where the cost is | Evidence |
|---|---|---|
| library hardening | a compare and a never-taken branch per checked access; a check the compiler cannot relate to the loop bound can block vectorisation | libc++ calls the fast mode low-overhead and constant-time; P3471R4 cites one deployment at "as low as 0.3%"; OpenSSF cites reports of up to 6% for `_GLIBCXX_ASSERTIONS` |
| `_FORTIFY_SOURCE=2` | checked libc calls | OpenSSF: about 0.1% |
| stack protector `-strong` | entry and exit of functions with arrays or address-taken locals | depends on the functions instrumented; `-all` is the variant to keep off latency-critical code |
| `-ftrivial-auto-var-init`, C++26 on GCC 16 | a `memset` of every uninitialised local buffer the optimiser cannot prove dead | measured: 4096 bytes per call; `[[indeterminate]]` opts one buffer out |
| `-z now` | start-up only | removes first-call symbol resolution from the hot path |
| Clang CFI | each checked indirect or virtual call | Clang: under 1% on one browser benchmark; the build cost is LTO |
| `-fcf-protection` | `endbr64` at indirect targets | OpenSSF: "typically mild" |
| speculative-load hardening, `/Qspectre-load` | every load | Microsoft: "high" |
| a seccomp filter | every system call runs every filter; under the kernel parameter `spectre_v2_user=seccomp` filtered threads also get the indirect-branch mitigation | a hot path without system calls pays nothing per message; read the kernel's policy on the target |
| TLS | handshake at connection set-up; symmetric work per record | `openssl speed -evp` on the target, then the latency harness |

Method, for any of them: two release builds that differ in exactly one measure, confirmed on the
binary; the latency distribution (p50, p99, p99.9, p99.99, maximum) from the harness in
`.claude/skills/cpp-profiling-observability/SKILL.md`; `perf stat -d` for instructions and branches
per operation; `perf annotate` to find the check in the hot loop. Then make the check provable
(iterate a span taken once, hoist one length check), move it to the boundary, or exempt one
function with a comment that names the measurement. Removing a check needs the measurement and a
proof that the result is correct (`.claude/rules/cpp/performance.md`, `.claude/rules/cpp/hot-path.md`).

## 5. Common mistakes

| Mistake | What goes wrong | Correct form |
|---|---|---|
| `if (offset + len > size)` on input | the sum wraps and the check passes | `if (offset > size \|\| len > size - offset)` |
| `int total = a + b; if (total < a) ...` | signed overflow is undefined; the check is deleted at `-O2` | check before adding, or `__builtin_add_overflow` |
| `reinterpret_cast<const Header*>(buf)` on received bytes | no object there, misaligned, length unchecked | decode field by field or `std::memcpy` after a length check |
| `printf(user_text)` | reads unpassed arguments, `%n` writes | `printf("%s", user_text)`, `std::format` |
| `memcmp(mac, expected, 32) == 0` | time leaks the matching prefix | `CRYPTO_memcmp`, `sodium_memcmp` |
| `memset(key, 0, sizeof key)` at the end of a function | removed as a dead store (measured on GCC and Clang) | `explicit_bzero`, `OPENSSL_cleanse`, `sodium_memzero`, `SecureZeroMemory` |
| `-D_GLIBCXX_ASSERTIONS` in one translation unit only | inconsistent checks, an ODR hazard | the whole build, from the command line |
| relying on `_FORTIFY_SOURCE` at `-O0`, or for a hand-written loop | it needs optimisation and only covers libc calls with known sizes | library hardening and bounds-safe code |
| `-fsanitize=undefined` on Clang expected to catch bad downcasts | Clang 23.1's group does not include `vptr` | add `-fsanitize=vptr` |
| trusting a `-fhardened` flag list in a build file | a later explicit option wins; one object can clear CET | check the binary |
| `SSL_VERIFY_NONE`, or verification without `SSL_set1_host` | any server is accepted | verify the peer and the host name |
| a random 96-bit nonce under one long-lived AES-GCM key | nonce reuse after enough messages | counter nonces, rotation, XChaCha20-Poly1305 |
| `std::mt19937` seeded from `std::random_device` for a token | predictable | the operating system's CSPRNG |
| a seccomp deny-list keyed on syscall numbers only | bypass through x32 numbers or io_uring | check the architecture and x32, allow-list, cover io_uring |
| sandboxing before opening what the hot path needs | `EPERM` at run time, or a sandbox loosened in a hurry | acquire, drop, restrict, accept |
| a secret in a string literal | public to anyone with the binary | read it at run time from the platform's secret store |

## 6. Proof to keep

| Claim | Evidence |
|---|---|
| The boundary code is memory-safe on what was tested | unit tests of every failure path, fuzz targets with properties replayed in CI, all under ASan and UBSan, plus MSan where the stack allows |
| The mitigations are in the artefact | `readelf` (or `dumpbin`) output on the shipped binary checked in CI: PIE, `GNU_RELRO` and `BIND_NOW`, `GNU_STACK` without `E`, CET notes, `__stack_chk_fail` and `__*_chk` references |
| The library checks are on | the build's printed configuration (`compiler-linker-hardening.md` section 5) and a test that a deliberate out-of-range access terminates |
| The hardening costs what we think | the latency distribution with and without each measure on the real workload, and the `perf annotate` of any check that shows up |
| The analysis is current | analyzer and CodeQL runs against a baseline with every finding triaged |
| The chain is controlled | pinned lock files, a scan with recorded decisions, an SBOM, two identical builds, a signature |
| The sandbox holds | a test that the denied operations fail (as in `sandboxing-and-platform.md`), and a benchmark with the sandbox on |

## 7. Trade-offs to state

- **Every production check costs something on some path.** The sources and measurements here
  say it is small for the common ones; none of them is about your loop. Measure, then fix the
  place rather than the build.
- **Library hardening and `-fno-rtti` are whole-program settings.** Mixing values across
  translation units is at best inconsistent and at worst an ABI or ODR problem.
- **Clang CFI and LTO change the build**: longer links, all-static class hierarchies, and a
  toolchain lock-in that a GCC or MSVC product does not have.
- **Sandboxes constrain your own tools.** LeakSanitizer failed under the example's Landlock
  ruleset; debuggers, profilers and crash handlers need a documented configuration.
- **Platform reach.** Linux is the primary platform; MSVC options and Windows APIs are covered
  where they were checked, and macOS was not examined.

## Related skills

- `.claude/skills/cpp-debugging/SKILL.md`: sanitizers in depth, fuzz targets and engines, core
  dumps and debug data.
- `.claude/skills/cpp-build-tooling/SKILL.md`: hardening and sanitizer flags in CMake, dependency
  pinning, clang-tidy.
- `.claude/skills/cpp-compilers-codegen/SKILL.md`: reading the generated code, LTO, linking and
  release-binary checks.
- `.claude/skills/cpp-memory-allocators/SKILL.md`: locked and pre-faulted memory, allocators that
  cooperate with sanitizers.
- `.claude/skills/cpp-low-latency-networking/SKILL.md`: event loops, io_uring and the sockets that
  TLS runs over.
- `.claude/skills/cpp-profiling-observability/SKILL.md`: the latency harness and `perf` used to
  measure every cost here.
- `.claude/skills/code-reviewer-cpp/SKILL.md`: the review format and severity scale the checklist
  uses.
