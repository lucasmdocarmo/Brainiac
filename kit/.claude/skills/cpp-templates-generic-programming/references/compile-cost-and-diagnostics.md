# Compile-time cost, code size and diagnostics of generic code

Templates move work from run time to compile time and multiply code by the number of distinct
arguments. This file is about keeping both under control: where the compiler spends its time on
templates, the limits it enforces, how to measure per translation unit and per build, how to keep the
hot path's machine code small, and how to make the errors readable. Checked on 2026-11-30 against the
GCC 16.2 manual (C++ dialect, developer and diagnostic-formatting options), the Clang 23.1 user's
manual, Microsoft Learn (C++ Build Insights, `vcperf` reference), the ClangBuildAnalyzer README, and
the working draft at eel.is. The limits quoted were observed on Compiler Explorer on 2026-11-30. The
build-measurement commands (`-ftime-trace` over a whole build, ClangBuildAnalyzer, `vcperf`) need a
local build and were **not executed here**; they are checked against their documentation.

How the linker keeps one copy of each instance, `extern template`, identical-code folding and
measuring code size with `nm` and `bloaty` are in
`.claude/skills/cpp-compilers-codegen/references/templates-modules-cross.md`, section 1; modules in
section 2 of the same file. This file does not repeat them.

## 1. Where the compile time goes

| Work | Grows with | Lever |
|---|---|---|
| parsing headers | size of everything included, in every translation unit | include less in widely used headers; forward declarations; modules |
| instantiating class and function templates | number of distinct argument lists, times the number of translation units that use them | fewer distinct specialisations; `extern template` for the heavy, common ones |
| overload resolution and substitution | candidates per call: every function template in the overload set is deduced and substituted, and every failed substitution is work | hidden friends and customisation point objects keep overload sets small (`references/lookup-and-customisation.md`); constrain early with concepts so failing candidates are rejected cheaply |
| recursive metaprograms | one instantiation per step, each kept for the rest of the translation unit | folds, pack expansions, `consteval` loops, pack indexing (C++26 draft) |
| constant evaluation | steps executed by the compiler's interpreter | do the work once per translation unit (a variable template), not once per call (`references/compile-time-programming.md`, section 3) |
| optimising and emitting every instance | every instance that is used, in every translation unit, before the linker discards duplicates | instantiate heavy templates in one translation unit; LTO and the linker remove the copies, not the work |

Two rules follow. Everything instantiated in a header is paid for once per including translation
unit. And the cost of a template is not its source size but the number of distinct instantiations
times their size: visiting two variants with `std::visit(f, a, b)` instantiates `f` for every pair of
alternatives (the visitor must be callable for all of them), so two variants of eight alternatives
make 64 instantiations.

## 2. Limits the compilers enforce

| Limit | GCC 16.2 | Clang 23.1 | MSVC 19.51 |
|---|---|---|---|
| template instantiation depth | 900 (manual: `-ftemplate-depth=n`, "as the compiler can run out of stack space before hitting 1024") | 1024 (observed: "recursive template instantiation exceeded maximum depth of 1024"); `-ftemplate-depth=n` | 1000 (observed: error C2999 "maximum template instantiation depth of 1000 exceeded") |
| `constexpr` call depth | `-fconstexpr-depth=n`; the standard's minimum is 512 | `-fconstexpr-depth=n` | |
| `constexpr` loop iterations | `-fconstexpr-loop-limit=n`, default 262144 | | |
| `constexpr` operations | `-fconstexpr-ops-limit=n`, default 33554432 | `-fconstexpr-steps=n` | |
| instantiation notes per error | `-ftemplate-backtrace-limit=n`, default 10 | `-ftemplate-backtrace-limit=n`, default 10 | |

Hitting a depth limit almost always means a metaprogram recurses where it should expand: replace the
recursion instead of raising the limit. A fold expression is not the whole answer, because it builds
one expression nested as deep as the pack is long. Observed on 2026-11-30 with `count_fold` below over
5000 elements: Clang 23.1 stopped with "instantiating fold expression with 5000 arguments exceeded
expression nesting limit of 2048" (the limit is `-fbracket-depth=n`); GCC 16.2 was killed for
exceeding Compiler Explorer's resource limits; MSVC 19.51 compiled it. Both GCC and Clang handled
2000 elements. For large packs, expand into a braced list, which is flat, and loop over it.

```cpp
// C++17
#include <array>
#include <cstddef>
#include <utility>

// Recursive: one class instantiation per step; Count<5000> exceeds every compiler's default depth.
template <std::size_t N>
struct Count {
    static constexpr std::size_t value = 1 + Count<N - 1>::value;
};
template <>
struct Count<0> {
    static constexpr std::size_t value = 0;
};
static_assert(Count<500>::value == 500);

// A fold has no instantiation depth, but it is one expression nested N levels deep.
template <std::size_t... I>
constexpr std::size_t count_fold(std::index_sequence<I...>) {
    return ((static_cast<void>(I), std::size_t{1}) + ... + 0);
}
static_assert(count_fold(std::make_index_sequence<1000>{}) == 1000);

// A pack expanded into a braced list is flat: N elements side by side, then an ordinary loop.
template <std::size_t... I>
constexpr std::size_t count_flat(std::index_sequence<I...>) {
    constexpr std::array<std::size_t, sizeof...(I)> ones{(static_cast<void>(I), std::size_t{1})...};
    std::size_t total = 0;
    for (const std::size_t one : ones) {
        total += one;
    }
    return total;
}
static_assert(count_flat(std::make_index_sequence<5000>{}) == 5000);

int main() { return 0; }
```

GCC also caches the results of nested `constexpr` calls up to a depth set by
`-fconstexpr-cache-depth=n` (default 8); the standard requires no such caching, so do not rely on a
repeated call being free on every compiler.

## 3. Measuring

Measure before changing anything; template cost is often concentrated in a few headers and a few
instantiations.

**Per translation unit, Clang:** `-ftime-trace` writes a Chrome trace-format JSON file next to the
object file (or to the path given as `-ftime-trace=<path>`); open it in a trace viewer such as
Perfetto or `chrome://tracing`. Events below `-ftime-trace-granularity` (500 microseconds by default)
are dropped. The trace separates parsing of each header, each class and function template
instantiation, and the optimiser and code generation of each function.

```bash
# not executed here: run in a build directory configured by the user
clang++ -std=c++20 -O2 -ftime-trace -ftime-trace-granularity=100 -c src/book.cpp -o build/book.o
# -> build/book.json
```

**Per translation unit, GCC:** `-ftime-report` prints the time per compiler pass to standard error
when compilation ends; `-ftime-report-details` splits infrastructure time per pass; `-fmem-report`
prints memory statistics. An excerpt for the block in section 2 (GCC 16.2 on Compiler Explorer; the
seconds mean nothing on another machine, the proportions are the point):

```text
 phase parsing                      :   0.61 ( 98%)    95M ( 96%)
 |overload resolution               :   0.53 ( 85%)    79M ( 80%)
 template instantiation             :   0.46 ( 73%)    79M ( 81%)
 TOTAL                              :   0.63           99M
```

Compare before and after on the same machine, and repeat the run: the times are process time and
vary between runs.

**Whole build, Clang:** ClangBuildAnalyzer (github.com/aras-p/ClangBuildAnalyzer) aggregates the
`-ftime-trace` files of a build and lists the files that took longest to parse and to generate code
for, the templates and template sets that took longest to instantiate, the functions that took
longest to compile, and the most expensive headers with how often and through which chains they were
included. It reads Clang's traces only (Clang 9 or later); linking and LTO are not captured.

```bash
# not executed here
ClangBuildAnalyzer --start build/        # before the build
cmake --build build                      # with -ftime-trace in the C++ flags
ClangBuildAnalyzer --stop build/ capture.bin
ClangBuildAnalyzer --analyze capture.bin
```

**Whole build, MSVC:** C++ Build Insights. `vcperf` (shipped with MSVC, open source) records a trace
of every MSVC process; template instantiation events are collected only at `/level3` and written only
with `/templates`. Administrator rights are needed unless the user ran `vcperf /grantusercontrol` once
and traces with `/noadmin`. The `.etl` trace opens in Windows Performance Analyzer (with the Build
Insights add-in), which has a Template Instantiations view; `/timetrace` writes a JSON file for a
browser trace viewer instead.

```bash
# not executed here: Developer Command Prompt for VS
vcperf /start /level3 TemplatesSession
msbuild app.sln /p:Configuration=Release
vcperf /stop /templates TemplatesSession build.etl
```

The repository's build commands, and whether to change its flags, are the user's decision
(`.claude/rules/cpp/performance.md`); these tools only add flags or trace a build that already exists.

## 4. Keeping the hot path's code small

Each distinct instantiation that runs on the hot path is machine code that must be in the instruction
cache. Generic code can quietly multiply it: the same algorithm for `int`, `long` and `unsigned`, the
same container for several element types, the same handler for every policy combination.

- Keep type-dependent code thin. Move the work that does not depend on the type into a non-template
  function and keep the template a wrapper that adapts types:

```cpp
// C++20
#include <cstddef>
#include <cstdint>
#include <span>
#include <type_traits>

// Type-independent core: compiled once, whatever types the callers hash.
std::uint64_t fnv1a(std::span<const std::byte> bytes) noexcept {
    std::uint64_t hash = 0xcbf29ce484222325ULL;
    for (const std::byte b : bytes) {
        hash ^= static_cast<std::uint64_t>(b);
        hash *= 0x100000001b3ULL;
    }
    return hash;
}

// Thin typed wrapper: per type, only the address and size differ. The constraint rejects types
// with padding, whose bytes would make equal values hash differently.
template <class T>
    requires std::is_trivially_copyable_v<T> && std::has_unique_object_representations_v<T>
std::uint64_t hash_of(const T& value) noexcept {
    return fnv1a(std::as_bytes(std::span{&value, 1}));
}

struct Key {
    std::uint32_t venue;
    std::uint32_t symbol;
};

int main() {
    const Key a{1, 7};
    const Key b{1, 7};
    const std::uint32_t c = 7;
    return (hash_of(a) == hash_of(b) && hash_of(a) != hash_of(c)) ? 0 : 1;
}
```

- Normalise types at the boundary: take `std::span<const T>` instead of a template parameter for the
  container, `std::string_view` instead of every string type, one integer width for an identifier.
- Measure code size per symbol (`nm -C --size-sort -S`, `bloaty -d symbols`) and the effect on the
  front end of the processor: `perf stat -e L1-icache-load-misses,iTLB-load-misses` and the front-end
  bound fraction of `perf stat --topdown`. Code size shows in the tail before it shows in the mean:
  compare p99.9 and p99.99 as well.
- The opposite mistake exists too: a non-template core called through a pointer or a `void*`
  interface cannot be inlined into the caller. Keep the thin wrapper for the work that benefits from
  inlining (small, called per message) and the shared core for the work that does not (large, or
  called per batch).

## 5. Readable errors

| Problem | Fix |
|---|---|
| the error appears deep inside the template body, below a long instantiation trail | constrain the template with a named concept so the error is at the call (`references/constraints.md`, section 3) |
| a long type is printed in full | GCC and Clang elide the common parts of two template types they compare (`[...]`); `-fdiagnostics-show-template-tree` (both) prints the difference as a tree; `-fno-elide-type` (both) prints everything |
| GCC's nested output | GCC 16 shows nested template diagnostics with indentation and bullets by default; `-fno-diagnostics-show-nesting` returns to flat text |
| a concept failure hides the reason | GCC: `-fconcepts-diagnostics-depth=<n>` (default 1) |
| too many or too few instantiation notes | `-ftemplate-backtrace-limit=<n>` (GCC and Clang, default 10; 0 for no limit in Clang) |
| a requirement that a concept cannot express (layout, size) | `static_assert` with a message in the template, placed first, so it fires before anything else is instantiated |

## Sources

All retrieved 2026-11-30.

- https://gcc.gnu.org/onlinedocs/gcc/C_002b_002b-Dialect-Options.html (`-ftemplate-depth` default
  900 and the reason; `-fconstexpr-depth` minimum 512; `-fconstexpr-loop-limit` 262144;
  `-fconstexpr-ops-limit` 33554432; `-fconstexpr-cache-depth` 8; `-ftemplate-backtrace-limit` 10;
  `-fconcepts-diagnostics-depth` 1)
- https://gcc.gnu.org/onlinedocs/gcc/Developer-Options.html (`-ftime-report`,
  `-ftime-report-details`, `-fmem-report`)
- https://gcc.gnu.org/onlinedocs/gcc/Diagnostic-Message-Formatting-Options.html
  (`-fdiagnostics-show-template-tree`, `-fno-elide-type`, nesting shown by default,
  `-fno-diagnostics-show-nesting`)
- https://clang.llvm.org/docs/UsersManual.html (`-ftime-trace`, `-ftime-trace-granularity` default
  500 microseconds, `-ftemplate-backtrace-limit` default 10, `-fno-elide-type`,
  `-fdiagnostics-show-template-tree`), https://clang.llvm.org/docs/ClangCommandLineReference.html
  (`-fconstexpr-depth`, `-fconstexpr-steps`)
- https://raw.githubusercontent.com/aras-p/ClangBuildAnalyzer/main/readme.md (commands, reports,
  Clang 9 or later, linking and LTO not captured)
- https://learn.microsoft.com/en-us/cpp/build-insights/get-started-with-cpp-build-insights?view=msvc-180,
  https://learn.microsoft.com/en-us/cpp/build-insights/tutorials/vcperf-and-wpa?view=msvc-180,
  https://learn.microsoft.com/en-us/cpp/build-insights/reference/vcperf-commands?view=msvc-180
  (`/level3`, `/templates`, `/timetrace`, `/noadmin`, `/grantusercontrol`, Template Instantiations view)
- https://eel.is/c++draft/variant.visit (the visitor must be valid for every combination of
  alternatives)
- Compiler Explorer, 2026-11-30: the depth limits in section 2 and the builds of every block
