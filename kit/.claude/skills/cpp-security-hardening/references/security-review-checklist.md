# Security review checklist for C++ changes

A checklist for reviewing a diff, ordered as `.claude/rules/cpp/security.md` is ordered, with the
question to ask, what to look for in the code, and where the detail lives. It adds no rule of its
own: every item is a rule from `.claude/rules/cpp/security.md`, `.claude/rules/cpp/error-handling.md` or
`.claude/rules/cpp/hot-path.md`, or a check explained in this skill's reference files. Severity uses
the scale of `.claude/skills/code-reviewer-cpp/SKILL.md`: a memory-safety or security defect on a
path that can execute is a **Blocker**; the same defect on a path nothing reaches yet is **Major**.

Use it in two passes. First, find where the diff touches a trust boundary (section 1); those
lines get every item. Second, scan the rest of the diff for the patterns in section 9.

## 1. Where is the trust boundary?

- [ ] Which data in this change was produced outside the process: socket, file, pipe, shared
      memory, environment, command line, configuration, the return of a C API or a plug-in?
- [ ] Where is it validated, and does code after that point take a validated type rather than a
      pointer and a length? (`input-handling.md` section 1)
- [ ] Does any new path skip the existing validator (a fast path, a replay path, a test hook that
      ships)?

## 2. Secrets

- [ ] No key, password, token or credential-bearing URL in source, CMake files, presets, tests,
      fixtures or committed environment files. A secret that reached git history must be rotated.
- [ ] No secret in a log line, exception message, assertion, debug dump or error returned to a
      caller.
- [ ] Secrets live in a fixed-size type that is not copyable and is wiped with a function the
      optimiser cannot remove (`explicit_bzero`, `SecureZeroMemory`, `OPENSSL_cleanse`,
      `sodium_memzero`), not in a `std::string` or a growing `std::vector`
      (`input-handling.md` section 7).
- [ ] Long-lived key material is locked and excluded from core dumps where the platform allows.

## 3. Memory safety at the boundary

- [ ] Every length, count, offset and index from input is compared with what remains, and with a
      limit the program chose, before it sizes an allocation, a copy, a loop or a recursion.
- [ ] Comparisons are written so they cannot wrap: `count > remaining`, not
      `offset + count > size`.
- [ ] No struct overlaid on received bytes with `reinterpret_cast`; fields are decoded one by one
      or copied with `std::memcpy` into a value (`.claude/rules/cpp/security.md` example).
- [ ] No `gets`, `strcpy`, `strcat`, `sprintf`, `scanf("%s")` in new code.
- [ ] A `std::string_view` or `std::span` does not outlive its buffer, and a `string_view`'s
      `data()` is not passed to a function that expects a terminated string.
- [ ] Access goes through `operator[]`, `front`, `first`, `subspan` of a container or view, not
      through `data()` plus arithmetic, so that library hardening can check it
      (`hardened-library-and-language.md` section 2).
- [ ] No reference, pointer, iterator or view into a container survives an operation that can
      reallocate it; no lambda or coroutine that captures by reference runs after the scope
      ends (`memory-safety-bug-classes.md` section 5).
- [ ] Downcasts use `dynamic_cast` or a design that makes them unnecessary; a `void*` callback
      context is cast back to exactly the type that was passed in.

## 4. Arithmetic on untrusted values

- [ ] Products for allocation sizes, sums of offsets and lengths, and differences of unsigned
      values are checked before they are computed (`__builtin_*_overflow`, `ckd_*` in C++26, or
      the division test).
- [ ] No overflow check written after a signed operation: the optimiser may delete it
      (`input-handling.md` section 2, measured).
- [ ] No signed and unsigned mixed in a comparison or a size calculation; narrowing goes through
      `std::in_range` (C++20) or an equivalent check.

## 5. Commands, formats, paths, queries

- [ ] No `system()` or `popen()` with a command line built from input; programs are started with
      an API that takes the arguments separately.
- [ ] Every format string is a literal: `std::format` with a compile-time format, `printf("%s", text)`.
      `std::vformat` is used only with trusted formats. Project logging functions that take a
      format are declared with `[[gnu::format(printf, m, n)]]`.
- [ ] A path from input is refused if absolute, resolved, and checked component by component to
      stay below the intended directory; where another party can write in that directory, the
      check happens in the kernel (`openat2` with `RESOLVE_BENEATH`) (`input-handling.md`
      section 4).
- [ ] Database access uses bound parameters.

## 6. Cryptography and randomness

- [ ] No home-made primitive, mode, MAC or protocol; the highest-level API of a maintained
      library is used (`crypto-and-randomness.md` section 1).
- [ ] TLS clients set `SSL_VERIFY_PEER`, a trust store, the expected host name (`SSL_set1_host`)
      and a minimum version; no switch can turn verification off in a shipped build.
- [ ] AEAD nonces cannot repeat under one key; decrypted data is used only after the tag
      verified.
- [ ] Secrets and MACs are compared with `CRYPTO_memcmp` or `sodium_memcmp`, never `memcmp` or
      `==`.
- [ ] Security-relevant random values come from the operating system's CSPRNG or the crypto
      library; no `rand()`, no `<random>` engine, no `std::random_device` relied on for secrecy;
      no modulo bias; a generator failure stops the operation.

## 7. Errors and logging

- [ ] Malformed input is reported as an error value or exception the caller handles, not with
      `assert` (which `NDEBUG` removes), and leaves no half-built object.
- [ ] Every return that reports failure is checked (`[[nodiscard]]` on new functions).
- [ ] Errors returned across the trust boundary say what failed, not how the system is built: no
      paths, queries, addresses or memory contents.
- [ ] Logs record identifiers and outcomes, not request bodies, tokens or personal data.
- [ ] Work per message is bounded: a hostile message cannot cost more than a valid one (no
      unbounded loop, recursion, allocation or retry driven by input).

## 8. Build, dependencies and the artefact

- [ ] Hardening flags, library hardening macros and sanitizer settings were not removed or
      weakened as a side effect (`.claude/rules/cpp/security.md`: they are the repo's decision).
      A proposed change to them comes with a measurement (`compiler-linker-hardening.md`
      section 9).
- [ ] New dependencies are pinned by content and were checked for maintenance, licence and known
      vulnerabilities; lock-file changes are part of the review (`supply-chain.md`).
- [ ] New warnings from the security set (`-Wformat=2`, `-Wconversion`, `-Wdangling`,
      `-Wunsafe-buffer-usage` where enabled) and new clang-tidy or analyzer findings are fixed or
      justified at the line.
- [ ] A change to a parser or decoder comes with tests for its failure paths and an updated fuzz
      target or corpus (`fuzzing-and-static-analysis.md` section 2).
- [ ] A new shared library exports only its interface; no secret or internal host name appears
      in the binary's strings (`reverse-engineering-awareness.md` section 5).
- [ ] A sandbox or privilege change keeps the order: acquire, drop, restrict, then accept input
      (`sandboxing-and-platform.md` section 1).

## 9. Patterns that are findings anywhere in the diff

| Pattern | Why | Usual severity |
|---|---|---|
| `reinterpret_cast<const Header*>(buffer)` on received bytes | alignment, aliasing, unchecked length, no object there | Blocker at a boundary |
| `memcpy(dst, src, len)` where `len` came from input and is not compared with `sizeof dst` | spatial overflow | Blocker |
| `count * sizeof(T)` from input without a check | wrapped size, small allocation, large copy | Blocker |
| `if (a + b < a)` with signed operands | deleted by the optimiser | Blocker when `a` or `b` comes from input |
| `std::string_view` member or return value pointing into a temporary or a reusable buffer | temporal | Blocker if reachable, else Major |
| `printf(msg)` with `msg` from input | reads arguments that were never passed; `%n` writes | Blocker |
| `std::vformat(user_text, ...)` | input controls formatting, field widths and so allocation size; malformed formats throw `std::format_error` | Major |
| `system(cmd + arg)` | command injection | Blocker |
| `memcmp(mac, expected, n) == 0` | timing leak of the secret | Blocker |
| `std::mt19937` or `rand()` seeding a token, session ID or nonce | predictable secret | Blocker |
| `SSL_VERIFY_NONE`, a missing `SSL_set1_host` | man-in-the-middle | Blocker |
| `assert(len <= max)` as the only check on input | gone under `NDEBUG` | Blocker |
| `catch (...) {}` around parsing | swallowed failure, half-built state continues | Major |
| a secret in a `std::string` or logged "for debugging" | copies and leaks | Major, Blocker if logged |
| `-fno-stack-protector`, `-U_FORTIFY_SOURCE`, hardening macro removed in a build file | mitigation lost for every function | Major, as a change the repo did not decide |
| `FetchContent` with `GIT_TAG main`, a download in a build script without a hash | unpinned code runs in the build | Major |

## 10. On a hot path

A security fix on a latency-critical path is reviewed with both checklists: this one and
`.claude/skills/code-reviewer-cpp/references/hot-path-review.md`.

- [ ] The check was made provable rather than removed: a span taken once, a hoisted length check,
      iteration instead of indexing (`hardened-library-and-language.md` section 3).
- [ ] A claim that a check is too expensive comes with the benchmark before and after, as
      percentiles, and the `perf annotate` of the loop; without it the check stays
      (`.claude/rules/cpp/performance.md`).
- [ ] A per-function exemption (`no_stack_protector`, `[[indeterminate]]`, `data()` access) has a
      comment that names the measurement and the reason it is safe.
- [ ] No allocation, system call or lock was added by the fix (a validation error path that
      formats a string or logs synchronously is a common one).

## Sources

The rules quoted are the kit's own: `.claude/rules/cpp/security.md`, `.claude/rules/cpp/error-handling.md`,
`.claude/rules/cpp/hot-path.md`, `.claude/rules/cpp/performance.md`. The checks behind each item are
sourced in the reference file named next to it.
