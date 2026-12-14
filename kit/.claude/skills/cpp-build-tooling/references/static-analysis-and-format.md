# Static analysis and formatting

clang-tidy, clang-format, cppcheck and include-what-you-use. Checked against the clang-tidy and
clang-format 23.1 documentation, the Cppcheck manual, the include-what-you-use README and CMake 4.5.1.
Every clang-tidy check named here is in the clang-tidy 23.1 check list. The YAML files were parsed for
syntax; the tools themselves were not run (see the note at the top of `SKILL.md`), except that the
starter `.clang-tidy` was checked with `clang-tidy --verify-config`. Re-checked on 2026-11-30 against
the 23.1 pages: the `HeaderFilterRegex` default, `NOLINT` globs, the clang-format `Standard` values
(`c++03` to `c++26`, `Latest`, `Auto`) and the Clang 23 release-note entry quoted below.

The repo's own `.clang-tidy` and `.clang-format` always win. What follows is for a repo that has
none, or for reviewing the ones it has.

## clang-tidy

### It needs the real compile commands

clang-tidy parses each file the way the compiler does, so it must know the include directories,
definitions and language standard. It reads them from a compilation database,
`compile_commands.json`:

```bash
cmake -S . -B build -G Ninja -DCMAKE_EXPORT_COMPILE_COMMANDS=ON
cmake --build build                         # generated headers must exist before analysing
clang-tidy -p build src/area.cpp src/shapes.cpp
```

- `CMAKE_EXPORT_COMPILE_COMMANDS` (3.5+) is implemented **only by the Makefile and Ninja
  generators**; the Visual Studio and Xcode generators ignore it. On Windows, configure with Ninja to
  get the file. It can also be set through the environment variable of the same name (3.17+).
- `-p <dir>` names the directory that contains `compile_commands.json`. Without `-p`, clang-tidy
  looks for the file in the parent directories of the first source file.
- A source file passed on the command line must be in the database. Headers are analysed through the
  sources that include them.
- Without a database, flags can be given after `--`:
  `clang-tidy file.cpp -- -std=c++20 -Iinclude`. Use that only for a quick experiment: the flags will
  not match the build.
- CMake's documentation notes that the database does not work well together with unity builds.
- If the code does not compile, clang-tidy reports `clang-diagnostic-error`, which cannot be
  disabled: fix the build first. A database produced for GCC can contain options Clang does not
  know; `--extra-arg` and `--removed-arg` adjust the command line.

### Running it over a project

```bash
run-clang-tidy -p build                     # every file in the database, in parallel
run-clang-tidy -p build -j 4 src/           # only files under src/, four jobs
run-clang-tidy -p build -fix                # apply the suggested fixes: review the result
```

`run-clang-tidy` is a script shipped with clang-tidy (the source file is `run-clang-tidy.py`; LLVM's
install step installs it as `run-clang-tidy`). It accepts most of clang-tidy's own options. By
default it uses all CPU cores.

`clang-tidy-diff.py` reports only on changed lines of a diff. It does not make the analysis faster,
and the clang-tidy documentation warns that it misses findings a change causes elsewhere, so it does
not replace a full run before a merge.

### Running it as part of the build

```bash
cmake -S . -B build -G Ninja "-DCMAKE_CXX_CLANG_TIDY=clang-tidy;-p;build"
```

- `CMAKE_CXX_CLANG_TIDY` (3.6+) initialises the `CXX_CLANG_TIDY` property of every target: a
  semicolon-separated command line. The Makefile and Ninja generators then run clang-tidy next to
  the compiler for each source file and report its findings as warnings.
- CMake appends the source file and, after `--`, the compiler command line. If the given command
  contains `-p` (3.25+), CMake leaves that out and clang-tidy uses the database instead.
- It is a setting for whoever builds (a preset or the command line), not for `CMakeLists.txt`: a
  project that hard-codes it forces every consumer to have clang-tidy.
- Every compilation now also runs the analyser, which makes each build slower. A separate CI job
  with `run-clang-tidy` keeps the normal build fast.
- The `SKIP_LINTING` source file property (3.27+) excludes single files, for example generated
  sources.

### A starter `.clang-tidy`

clang-tidy reads the `.clang-tidy` file in the closest parent directory of each source file.

The kit has one starter configuration, for a repo that has none:
`.claude/skills/code-reviewer-cpp/assets/clang-tidy-starter.clang-tidy`. Copying it to the repo root
as `.clang-tidy` is a change the user decides. Every check name in it is in the clang-tidy 23.1 check
list, and the file passed `clang-tidy --verify-config` on clang-tidy trunk (24.0.0git, 2026-11-26).
Its header comments give the reason for each removed check. It only reports; a CI gate changes two
keys:

```yaml
# Findings that fail the run. Start with the bug-finding families.
WarningsAsErrors: 'bugprone-*,cert-*,clang-analyzer-*,concurrency-*,performance-*'

# Report findings in the project's own headers only (paths are matched as regular expressions).
HeaderFilterRegex: '.*/(include|src|tests)/.*'
```

Why the file looks the way it does:

- **`-*` first, then families by name, then the removals.** The globs are processed in order.
  `Checks: '*'` would also switch on families written for one code base or platform (`abseil-`,
  `altera-`, `android-`, `fuchsia-`, `google-`, `llvm-`, `llvmlibc-`, `zircon-` and others), whose
  rules contradict each other and your style. It would also enable every check a future release adds.
- **The families chosen:** `bugprone-` (bug-prone constructs), `cert-` (CERT secure coding),
  `clang-analyzer-` (the Clang Static Analyzer), `concurrency-`, `cppcoreguidelines-` (C++ Core
  Guidelines), `misc-`, `modernize-`, `performance-`, `portability-`, `readability-`.
- **The removed checks** are style choices rather than defects: flagging adjacent parameters of the
  same type, static variables whose initializer may throw, literal numbers, non-private data
  members, pointer arithmetic and `reinterpret_cast` (normal in low-level code), functions not written
  with a trailing return type, every use of `#pragma once`, short identifiers and lower-case literal
  suffixes. A check and its alias are two names, and disabling one leaves the other reporting, so the
  file lists both (for example `readability-magic-numbers` and
  `cppcoreguidelines-avoid-magic-numbers`). Remove more only for a stated reason; each removal is a
  decision of the repo.
- **No naming convention is set.** `readability-identifier-naming` reports nothing until it is given
  options, and the repo's existing style is the rule (`.claude/rules/cpp/coding-style.md`).
- **`modernize-*` follows the newest standard clang-tidy knows.** Some of its checks suggest
  features of C++20 or C++23 (`modernize-use-ranges`, `modernize-use-std-format`,
  `modernize-use-std-print`). clang-tidy analyses with the standard from the compile command; if a
  suggestion does not fit the repo's standard or its supported compilers, disable that check.
- **`WarningsAsErrors`** takes the same glob syntax and only upgrades checks that are enabled. A
  finding in those families then makes clang-tidy exit with a failure, which is what a CI gate needs.
  Growing the list over time is easier than starting with `*` and suppressing.
- **`HeaderFilterRegex`** decides for which headers findings are shown; the main file is always
  shown and system headers never are (unless `SystemHeaders` is set). clang-tidy 22 and later
  document `.*` as the default (all non-system headers); the documentation of earlier releases states
  no default. Set it explicitly, and make it match only your own directories so that headers of
  dependencies fetched into the build tree are left out. `ExcludeHeaderFilterRegex` removes paths
  again.
- **`CheckOptions`** are `<check>.<option>` keys; each check's page lists its options.
- A `.clang-tidy` in a subdirectory replaces the parent's unless it sets
  `InheritParentConfig: true`. A common use is a relaxed file in `tests/`.
- `clang-tidy --verify-config` checks that every check and option named in the file exists;
  `clang-tidy --list-checks` shows what the configuration enables; `--dump-config` prints the
  effective configuration; `--explain-config` says where each check was enabled.

Clang's own warnings appear in clang-tidy as `clang-diagnostic-<warning-name>`. The `Checks` list
can filter them but cannot turn on a compiler warning: that comes from the flags in the compile
command.

### Suppressing a finding

First try to fix the code, or use the check's own mechanism (many checks document one). When a
finding must stay, suppress exactly that check on exactly that code, and say why:

```cpp
// C++17
#include <cstddef>
#include <cstdint>
#include <cstring>

struct Header {
    std::uint32_t magic;
    std::uint32_t length;
};

// One line, one named check, and the reason.
// NOLINTNEXTLINE(cppcoreguidelines-avoid-non-const-global-variables): set once at start-up, read-only afterwards
int g_verbosity = 0;

[[nodiscard]] Header read_header(const unsigned char* bytes) noexcept {
    Header header{};
    std::memcpy(&header, bytes, sizeof header);
    return header;
}

// A block: the same check name on BEGIN and END.
// NOLINTBEGIN(cppcoreguidelines-pro-bounds-pointer-arithmetic): the caller guarantees `count` elements
[[nodiscard]] std::uint32_t sum(const std::uint32_t* values, std::size_t count) noexcept {
    std::uint32_t total = 0;
    for (std::size_t i = 0; i < count; ++i) {
        total += *(values + i);
    }
    return total;
}
// NOLINTEND(cppcoreguidelines-pro-bounds-pointer-arithmetic)

int main() {
    const unsigned char raw[sizeof(Header)] = {};  // NOLINT(cppcoreguidelines-avoid-c-arrays): fixed wire format
    const std::uint32_t values[] = {1, 2, 3};      // NOLINT(cppcoreguidelines-avoid-c-arrays): test data
    const Header header = read_header(raw);
    return (header.magic == 0 && sum(values, 3) == 6 && g_verbosity == 0) ? 0 : 1;
}
```

| Comment | Applies to |
|---|---|
| `// NOLINT(check-name)` | the line it is on |
| `// NOLINTNEXTLINE(check-name)` | the next line |
| `// NOLINTBEGIN(check-name)` ... `// NOLINTEND(check-name)` | every line in between |

- Always give the check name. A bare `// NOLINT` silences every check on the line, including ones
  added later.
- Several names are separated by commas; globs are allowed (`NOLINT(google*)`); negative globs are
  ignored.
- `NOLINT` applies to a line, not to a function or a declaration that spans several lines.
- Text after the closing parenthesis is free: use it for the reason.

## clang-format

```bash
clang-format --dry-run --Werror src/area.cpp include/geometry/area.hpp   # gate: exit status tells
clang-format -i src/area.cpp                                             # rewrite in place
clang-format --version                                                   # which release is this?
```

- `--dry-run` (or `-n`) changes nothing and prints what would change as warnings; `--Werror` turns
  those into errors, so the command fails when a file is not formatted. This is the CI gate.
- `-i` edits the files in place. Without `-i` and without `--dry-run` the formatted text goes to
  standard output.
- The style comes from the `.clang-format` (or `_clang-format`) file in the closest parent directory
  of each file; `--style=file` is the default. `--style=file:<path>` names a specific file.
- `.clang-format-ignore` files list paths clang-format must skip (third-party code, generated code).
- Format only the lines you change when working in an existing repo
  (`.claude/rules/cpp/coding-style.md`).

A small `.clang-format`:

```yaml
# .clang-format
BasedOnStyle: LLVM
Language: Cpp
Standard: c++20
ColumnLimit: 100
IndentWidth: 4
AccessModifierOffset: -4
PointerAlignment: Left
NamespaceIndentation: None
InsertNewlineAtEOF: true
IncludeBlocks: Preserve
```

- `BasedOnStyle` supplies every option the file does not set. The presets are `LLVM`, `GNU`,
  `Google`, `Chromium`, `Microsoft`, `Mozilla` and `WebKit`.
- `Standard` tells the formatter which language version to parse (`c++20`, `c++23`, `Latest`,
  `Auto`); keep it equal to the repo's standard.
- `InsertNewlineAtEOF` needs clang-format 16 or later. The style options page gives the release that
  introduced each option.
- `IncludeBlocks: Preserve` sorts each block of `#include` lines separately and does not merge
  blocks. Changing the include order can change behaviour when headers are not self-contained.
- `clang-format --style=llvm --dump-config` prints a complete file to start from.

**Pin the version.** The output of clang-format is not stable across releases:

- A configuration file that uses an option a given release does not know is rejected by that
  release (unless `--Wno-error=unknown` is passed, and then the option is simply not applied).
- Releases change formatting behaviour and even the presets: the Clang 23 release notes, for
  example, add the option `AllowShortRecordOnASingleLine` and set it to `EmptyAndAttached` for the
  `LLVM` style. A file
  formatted by one release can therefore be reported as unformatted by another.

So the repo states one clang-format version (in its contributing notes, its CI image and its
development container), CI runs exactly that version, and a version upgrade is its own change that
reformats the code in one step. The same holds for clang-tidy: checks are added, renamed and gain
new findings in every release.

## cppcheck

Cppcheck is an independent static analyser with its own parser. Its manual states the aim of
reporting only real errors with as few false positives as possible, with a focus on undefined
behaviour and dangerous constructs. It is a useful second opinion next to clang-tidy, not a replacement.

```bash
cppcheck --project=build/compile_commands.json --enable=style --inline-suppr -ithird_party
```

`--project=` reads a compilation database, so cppcheck sees the same definitions and include paths as
the build. Its messages have a severity (`error`, `warning`, `style`, `performance`, `portability`,
`information`); `--enable=style`, the form the manual's examples use, turns on more than the default
set. `-i<dir>` skips sources in a directory. Findings are
silenced by id, on the command line with `--suppress=<id>:<file>` or, with `--inline-suppr`, by a
`// cppcheck-suppress <id>` comment on or above the line.
`--check-level=exhaustive` trades time for deeper analysis and suits a nightly job. CMake can run it
during the build through `CMAKE_CXX_CPPCHECK` (3.10+), which has the same trade-offs as
`CMAKE_CXX_CLANG_TIDY`. By default Cppcheck exits with 0 even when it reports findings; `--error-exitcode=<n>` makes it return
`n` instead when errors are found (Cppcheck help text, `cli/cmdlineparser.cpp`), which is what a CI gate needs.

## include-what-you-use

include-what-you-use (IWYU) is a Clang-based tool that checks that each file includes the headers
for the symbols it uses and nothing else; its fixer script also adds and removes forward
declarations. Fewer and more precise includes mean less to recompile after a header changes.

```bash
cmake -S . -B build -G Ninja "-DCMAKE_CXX_INCLUDE_WHAT_YOU_USE=include-what-you-use"
cmake --build build        # IWYU runs with each compilation and prints its suggestions
```

`CMAKE_CXX_INCLUDE_WHAT_YOU_USE` (3.3+) is a semicolon-separated command line, like the clang-tidy
variable; IWYU's own options are passed after `-Xiwyu`. Three cautions from its own README: the
project describes itself as experimental; each IWYU release is built against one Clang release, so
the two must match; and its suggestions are not always right. Review them, and where a suggestion
is wrong, record the intent in the code with an IWYU pragma such as `// IWYU pragma: keep` on the
include. clang-tidy's `misc-include-cleaner` check (unused and missing includes, main file only) covers
part of the same ground from inside clang-tidy.

## Sources

- clang-tidy 23.1: "Clang-Tidy" (usage, options, configuration files, automation scripts,
  suppressing diagnostics) and the check list;
  https://releases.llvm.org/23.1.0/tools/clang/tools/extra/docs/clang-tidy/ ; the same page for
  releases 18.1, 21.1 and 22.1 (header filter default); `clang-tidy/tool/CMakeLists.txt` in the LLVM
  23.1 source (installed script names).
- clang-format 23.1: "ClangFormat", "Clang-Format Style Options", Clang 23.1 release notes;
  https://releases.llvm.org/23.1.0/tools/clang/docs/
- CMake 4.5.1: `CMAKE_EXPORT_COMPILE_COMMANDS`, `<LANG>_CLANG_TIDY`, `CMAKE_<LANG>_CPPCHECK`,
  `CMAKE_<LANG>_INCLUDE_WHAT_YOU_USE`.
- Cppcheck manual, https://cppcheck.sourceforge.io/manual.html and `man/manual.md` in its
  repository.
- include-what-you-use README, https://github.com/include-what-you-use/include-what-you-use
