# BRAINIAC foundations for C++

The C++ part of Brainiac: the five foundations every C++ change follows, the commands that verify a
change, and the C++ tools the safety rules cover. It applies to every kind of C++ project (libraries,
command-line tools, services, embedded, low-latency and systems code). The rules that are the same in
every language (git, billing, publishing and installing, the progress log) are in
`.claude/brainiac/BRAINIAC.md`; read that file first.

## Installing, publishing and machine-wide state

The shared rule is in `.claude/brainiac/BRAINIAC.md`: nothing leaves the repo and nothing on the
machine changes without the user. For this language that means:

- **Never install outside the repo.** `cmake --install` without `--prefix`, the `install` build target,
  `make install` and `ninja install` write to the configured install prefix, which defaults to a system
  directory (`/usr/local`, or `Program Files` on Windows). Install into a directory inside the repo with
  `cmake --install <build-dir> --prefix <dir>`, or ask. Never use `sudo` or an elevated shell for a build.
- **Never delete or empty a cache every project shares:** the Conan home (`~/.conan2`, or `CONAN_HOME`),
  the vcpkg binary cache (`VCPKG_DEFAULT_BINARY_CACHE`, `%LOCALAPPDATA%\vcpkg\archives`,
  `~/.cache/vcpkg/archives`), the ccache directory (`CCACHE_DIR`; `ccache --clear` empties it). Deleting
  this repo's own build directory is fine.
- **Never upload or publish a package** (`conan upload`, a registry push): the user does that.
- **Never change user-wide build integration** (`vcpkg integrate install` or `remove`) or the system's
  compilers, SDKs and package sets without asking. Installing a system package (`apt`, `brew`, `winget`,
  `choco`) is the user's decision too.

The `pre-bash-guard.sh` hook blocks several of these (`cmake --install` without `--prefix`, the
install targets, shared-cache deletion, `conan upload`, `vcpkg integrate`; the full list is in
`.claude/hooks/README.md`) when they run through the Bash tool. It does not block `sudo` or system
package managers, and it does not read PowerShell commands: the rules above apply regardless.

## The five foundations

1. **Ownership and lifetime are explicit; no undefined behaviour.** Every resource is owned by an object
   whose destructor releases it (RAII; C++ Core Guidelines R.1). A raw pointer or reference never owns
   (R.3): own with a value, a container, `std::unique_ptr` (`std::make_unique`), or `std::shared_ptr`
   only when ownership is really shared. No `new`/`delete`, `malloc`/`free` or manual `close()` in
   application code. A view (`std::string_view`, `std::span`, an iterator, a reference, a lambda capture
   by reference) must not outlive what it refers to. No out-of-bounds access, no use after free, no
   signed integer overflow, no data race, no read of an uninitialised value, no access through a pointer
   of an unrelated type: each is undefined behaviour (the C++26 draft makes reading an uninitialised
   automatic variable erroneous behaviour instead, which is still a bug), and a program with undefined
   behaviour has no guaranteed meaning even if the tests pass. A moved-from object is only assigned to
   or destroyed unless its type documents more. Prefer checked access and the standard containers and
   algorithms to pointer arithmetic and C arrays; avoid C-style casts and `reinterpret_cast`, and
   justify each one that stays in a comment.
2. **Errors follow one strategy, and none is ignored.** Use the error strategy the repo already uses
   (exceptions, error codes, or a result type such as C++23's `std::expected`) and don't mix a second one
   in. Whatever the strategy: never discard a return value that reports failure (mark such functions
   `[[nodiscard]]`), never swallow an exception with an empty `catch`, never let an exception leave a
   destructor, and keep every function at least basic-exception-safe (no leak, no broken invariant) when
   it can throw. Code built with exceptions disabled must not call anything that throws. Validate input
   at the boundary; an assertion is for a bug, not for bad input.
3. **Secrets stay out of the repo and out of the logs.** No credentials, tokens, keys or connection
   strings in source, in CMake files, in presets, in tests or in committed `.env` files: read them from
   the environment or the platform's secret store at run time. Never log a secret, a token, a request or
   response body, or personal data. New code does not call the unbounded C string functions (`gets`,
   `strcpy`, `strcat`, `sprintf`) and never passes outside input as a format string.
4. **Small, verified steps.** Change only what the task needs. Every change builds with warnings treated
   as errors, is formatted with the repo's `.clang-format`, passes the repo's clang-tidy checks, keeps
   every test green and adds tests for new behaviour. Code that touches memory, lifetimes or threads is
   also run under the sanitizers. Run the commands below before calling work done; "it should compile"
   is not a result. When the compiler and your expectation disagree, read the diagnostic: one compiler
   accepting code does not make it valid C++.
5. **The build, the standard and the dependencies are explicit.** The language standard is the one the
   repo sets (`CMAKE_CXX_STANDARD` with `CMAKE_CXX_STANDARD_REQUIRED ON` and `CMAKE_CXX_EXTENSIONS OFF`);
   don't raise it, and don't use a newer standard's feature, as a side effect. The kit covers C++11, 14,
   17, 20, 23 and the C++26 draft: find the standard first and check what it has in the `cpp-standards`
   skill (`.claude/skills/cpp-standards/SKILL.md`; the rule is `.claude/rules/cpp/cpp-standard.md`). C++23
   is the current published standard; C++26 is still a draft, so use it only where the repo already
   does. Build settings belong to targets (`target_compile_features`, `target_compile_options`, `target_link_libraries` with
   `PRIVATE`/`PUBLIC`/`INTERFACE`), not to global flags. Dependencies come from the repo's manifest
   (`vcpkg.json`, a Conan `conanfile`, `FetchContent` or CPM with a pinned version) and stay pinned
   (`builtin-baseline`, `conan.lock`); add one only after checking its licence and maintenance, and
   never vendor a copy by hand.

## Commands

A repo with `CMakePresets.json` (the names come from the file; `cmake --list-presets=all` lists every
kind, plain `cmake --list-presets` only the configure presets):

```bash
cmake --preset <name>                                          # configure
cmake --build --preset <name>                                  # build
ctest --preset <name> --output-on-failure --no-tests=error     # test
```

A repo without presets:

```bash
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Debug -DCMAKE_COMPILE_WARNING_AS_ERROR=ON -DCMAKE_EXPORT_COMPILE_COMMANDS=ON
cmake --build build --parallel
ctest --test-dir build --output-on-failure --no-tests=error
```

Style and static analysis:

```bash
clang-format --dry-run --Werror <files>            # formatting gate (-i formats in place)
clang-tidy -p build <files>                        # needs build/compile_commands.json
```

Sanitizers (GCC and Clang; a separate build directory for each configuration):

```bash
-fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer -g    # memory errors and undefined behaviour
-fsanitize=thread -g                                                               # data races; never together with address
```

Notes that decide whether these work:

- **Warnings as errors.** `CMAKE_COMPILE_WARNING_AS_ERROR` needs CMake 3.24 or later. The warning sets
  themselves are the repo's: typically `-Wall -Wextra -Wpedantic` for GCC and Clang, `/W4 /permissive-`
  for MSVC.
- **`compile_commands.json`** is written only by the Ninja and Makefile generators, not by the Visual
  Studio or Xcode generators. On Windows, configure with Ninja to use clang-tidy.
- **Sanitizer flags go on both the compile and the link line.** AddressSanitizer, ThreadSanitizer and
  MemorySanitizer cannot be combined with each other. Without `-fno-sanitize-recover`, most
  UndefinedBehaviorSanitizer findings print a report and the test still exits with 0.
- **MSVC** has, of these, AddressSanitizer only (`/fsanitize=address`; no undefined-behaviour or
  thread sanitizer), and not together with `/RTC`, `/ZI` (Edit and Continue) or incremental linking.
- **`ctest --test-dir`** and test presets need CMake 3.20 or later; `--no-tests=error` (CMake 3.17 or
  later) makes an empty test run fail instead of passing, and on the command line it overrides a test
  preset's `noTestsAction`.

Use the repo's own commands when it has them (presets, a `Makefile` or `justfile`, scripts, or the
commands in its `AGENTS.md`): they win over this list. A repo that builds with another system (Bazel,
Meson, MSBuild, plain Make) uses that system's commands; the gates stay the same.

## Comments and documentation

- **A comment says why, not what:** the reason, the constraint, the trade-off, the ticket or spec.
  Don't write one that restates the code. When the code under a comment changes, fix or delete the
  comment. No commented-out code.
- **"What" is fine** for a non-obvious algorithm, units and ranges, a workaround (with its link), every
  cast or pointer operation that needs justifying, and the reason for every suppression (`// NOLINT`
  with the check's name, `#pragma warning`, `[[maybe_unused]]`).
- **Document a public interface with what the signature can't show:** ownership and lifetime of
  pointer and reference parameters and results, preconditions, what is thrown or returned on failure,
  thread-safety, complexity when it matters. Use the repo's documentation style (Doxygen where it uses it).
- This applies to the lines you write or change: don't strip a repo's existing comments as a side effect.

```cpp
#include <cstddef>
#include <span>   // C++20

/// Returns a view of the next record in `buffer`, or an empty span when fewer than
/// `kHeaderSize` bytes remain. The result points into `buffer` and is valid only while
/// `buffer`'s storage is. Does not throw.
[[nodiscard]] std::span<const std::byte> next_record(std::span<const std::byte> buffer) noexcept;
```

## Working on an existing repo

The repo's own rules come first. Its `AGENTS.md`, its language standard, its `.clang-format` and
`.clang-tidy`, its error strategy, its naming and its layout decide; this file fills the gaps. Don't
reformat files you aren't changing, don't modernise code you weren't asked to touch, don't change a public
header's ABI or API as a side effect, and don't swap the build system or the package manager. A change of
that kind is its own task, agreed with the user. The safety rules (git, billing, installing and publishing in `.claude/brainiac/BRAINIAC.md`; secrets above)
apply whatever the repo says, unless the user decides otherwise.

## Know before you claim

C++ is large, and its rules differ by standard, compiler and library. A confident wrong answer costs more
than a lookup. Before stating a fact about the language, the standard library, a compiler or a build tool,
confirm it: compile it with the repo's compiler and standard, read the reference, or check the matching
skill in `.claude/skills/`. Say which standard and which compiler an answer assumes when it matters, and
say plainly when something is unverified.
