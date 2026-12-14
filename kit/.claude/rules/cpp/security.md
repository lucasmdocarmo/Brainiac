---
paths:
  - "**/*.{cpp,cc,cxx,c++,cppm,ixx,c,h,hh,hpp,hxx,h++,ipp,inl,tpp}"
  - "**/CMakeLists.txt"
  - "**/*.cmake"
  - "**/CMakePresets.json"
description: >
  Security rules for C++ code: secrets, memory safety at trust boundaries, arithmetic on
  untrusted values, command and format strings, hardening, dependencies and logging.
---

# Security Rules

## Secrets

- **Never put a secret in source, a CMake file, a preset, a test or a committed `.env` file.** Read it
  from the environment or the platform's secret store at run time. A secret that reaches git history is
  compromised and must be rotated.
- **Never print a secret**: not in a log line, an exception message, an assertion or a debug dump.

## Memory safety at trust boundaries

- **Validate external input where it enters** (network, files, environment, command line, a C API) and
  check every length before using it. Code past the boundary takes a validated type, not a raw pointer
  and a size.
- **Never call the unbounded C string functions in new code**: `gets` (removed from the language in
  C++14), `strcpy`, `strcat`, `sprintf`, `scanf("%s")`. Use `std::string`, `std::string_view`,
  `std::span`, and `std::format` (C++20) or `snprintf` with the destination size.
- **A view does not own.** `std::string_view` and `std::span` must not outlive the buffer they point
  into, and a `std::string_view` is not guaranteed to be null-terminated: never pass its `data()` to a
  function that expects a C string.

```cpp
// DO
std::optional<Header> parse_header(std::span<const std::byte> buf) {
    if (buf.size() < sizeof(Header)) return std::nullopt;
    Header h;
    std::memcpy(&h, buf.data(), sizeof h);   // size checked above; memcpy avoids an aliasing violation
    return h;
}

// DON'T
Header* parse_header(const char* buf) {
    return (Header*)buf;   // no length check, breaks alignment and aliasing rules
}
```

## Arithmetic on untrusted values

- **Check before you compute.** Signed integer overflow is undefined behaviour; unsigned arithmetic
  wraps silently. For a length, an offset, an index or an allocation size that input can influence,
  test the operands against the limit before adding or multiplying.
- **Don't mix signed and unsigned in a comparison or a size calculation**, and don't narrow with a
  cast without checking the range first (`std::in_range`, `std::cmp_less` and friends, C++20).

```cpp
// DO
if (count > std::numeric_limits<std::size_t>::max() / sizeof(Item)) return Error::TooLarge;
const std::size_t bytes = count * sizeof(Item);

// DON'T
const std::size_t bytes = count * sizeof(Item);   // wraps, then a small buffer is allocated
```

## Commands, format strings and paths

- **Never run a command line built from input**: no `system()` or `popen()` with a concatenated
  string. Use an API that takes the program and its arguments separately.
- **Never pass input as a format string.** The format is a literal: `std::printf("%s", text)`, never
  `std::printf(text)`.
- **Never build a query from input by concatenation.** Use the database library's bound parameters.
- **Treat a path from input as hostile.** Appending to a `std::filesystem::path` with `/` replaces the
  whole path when the right-hand side is absolute, and `..` components are kept as written: check that
  the result stays inside the directory you intend before opening it.

## Hardening and analysis

These are the repo's decision; don't add or remove them as a side effect. Where the repo has none,
propose them.

- **Release builds (GCC and Clang):** `-D_FORTIFY_SOURCE=2` or `=3` (it takes effect only with
  optimisation on, `-O1` or higher), `-fstack-protector-strong`, and the standard library's checks:
  `-D_GLIBCXX_ASSERTIONS` for libstdc++, `-D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_FAST` for
  libc++. GCC 14 and later has `-fhardened`, one option for a set of these, on GNU/Linux targets only.
- **Sanitizer builds are for tests, not for production.** Run the test suite under AddressSanitizer
  and UndefinedBehaviorSanitizer, and under ThreadSanitizer for concurrent code
  (`.claude/brainiac/cpp.md`, "Commands"). What may ship in production (UBSan in trap mode for
  signed overflow, Clang CFI) is a separate decision with its cost measured
  (`.claude/skills/cpp-security-hardening/SKILL.md`).
- **clang-tidy checks worth having on** (names change between releases: in clang-tidy 23.1 every
  `cert-*` name is an alias of a check in another group; confirm with
  `clang-tidy --list-checks -checks=*`): the `bugprone-*` and `cert-*` groups,
  `cppcoreguidelines-owning-memory`, `cppcoreguidelines-no-malloc`,
  `cppcoreguidelines-pro-bounds-pointer-arithmetic`, `cppcoreguidelines-pro-type-reinterpret-cast`,
  and for the C string functions `clang-analyzer-security.insecureAPI.strcpy` and
  `clang-analyzer-security.insecureAPI.gets`. `bugprone-unsafe-functions` alone does not report
  `strcpy`, `strcat` or `sprintf` on a platform without the Annex K `_s` functions.

## Dependencies

- **Dependencies come from the repo's manifest and stay pinned** (`vcpkg.json` with a
  `builtin-baseline`, a Conan `conanfile` with `conan.lock`, or `FetchContent` with a commit hash or a
  release tag, never a moving branch). Never vendor a copy by hand or download a library in a build
  script without a checksum.
- **A dependency's build runs code on the build machine** (its CMake files, its portfile or recipe).
  Add one only after checking who maintains it, its licence and its known vulnerabilities.

## Cryptography

- **Never write your own cryptographic primitive or protocol**, and never compare secrets with
  `memcmp` or `==` (neither is constant-time). Use a maintained, reviewed library and its comparison
  function.
- **Random values used for security** (tokens, keys, nonces) come from the operating system's
  cryptographically secure source, never from `rand()` or a `<random>` engine such as `std::mt19937`.

## Logging and errors

- **Never log a secret, a token, a request or response body, or personal data.** Log identifiers and
  outcomes.
- **An error returned to a caller outside the trust boundary says what failed, not how the system is
  built**: no file paths, queries, internal addresses or memory contents.
