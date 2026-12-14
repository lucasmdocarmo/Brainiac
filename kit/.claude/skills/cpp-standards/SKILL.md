---
name: cpp-standards
description: What each C++ standard adds, removes and requires - C++11, C++14, C++17, C++20, C++23 and the C++26 draft - with compiler and library support, feature-test macros and pitfalls. Use to find out which standard a repo builds with, whether a language or library feature is available there, how to write code that works across standards, what breaks when a repo moves to a newer standard, or which form of an idiom fits the standard in use.
---

# C++ standards: C++11 to C++26

One reference file per standard, each with the language features, the library features, what was
deprecated or removed, guidance for using the features well, and examples that were compiled on current
compilers. Facts were checked against cppreference, the GCC, Clang and Microsoft status pages and the
ISO C++ site on 2026-11-25, and the version-sensitive ones again on 2026-11-30 (draft status, compiler
switches and defaults, library support, by feature-test macro probes on Compiler Explorer); each file
lists its sources.

| Standard | ISO document | `__cplusplus` | GCC and Clang | MSVC | `CMAKE_CXX_STANDARD` | Reference |
|---|---|---|---|---|---|---|
| C++11 | ISO/IEC 14882:2011 | `201103L` | `-std=c++11` | no switch; built as C++14 | `11` | `references/cpp11.md` |
| C++14 | ISO/IEC 14882:2014 | `201402L` | `-std=c++14` | `/std:c++14` (the default and the lowest mode) | `14` | `references/cpp14.md` |
| C++17 | ISO/IEC 14882:2017 | `201703L` | `-std=c++17` | `/std:c++17` | `17` (CMake 3.8+) | `references/cpp17.md` |
| C++20 | ISO/IEC 14882:2020 | `202002L` | `-std=c++20` | `/std:c++20` | `20` (CMake 3.12+) | `references/cpp20.md` |
| C++23 | ISO/IEC 14882:2024 | `202302L` | `-std=c++23` | `/std:c++23` (Build Tools 14.52+), `/std:c++23preview` before | `23` (CMake 3.20+) | `references/cpp23.md` |
| C++26 | draft, not published | not final | `-std=c++26` (GCC 14+, Clang 17+) | no switch; `/std:c++latest` | `26` (CMake 3.25+) | `references/cpp26.md` |

C++23 is the current published standard. C++26 is a draft: its first approval ballot failed and a
second is pending (details and date in `references/cpp26.md`).

## 1. Find the standard the repo builds with

Never assume it, and never rely on the compiler's default: defaults differ between compilers and change
between releases.

- **CMake:** look for `CMAKE_CXX_STANDARD`, the `CXX_STANDARD` target property, and
  `target_compile_features(... cxx_std_NN)`, in `CMakeLists.txt`, the presets and any toolchain file.
  `CMAKE_CXX_STANDARD_REQUIRED ON` matters: without it CMake silently falls back to an older standard
  when the compiler lacks the requested one.
- **The real command line:** `build/compile_commands.json` shows the `-std=` or `/std:` each file gets.
  This is the authority when the build files are hard to follow.
- **Other build systems:** `-std=` in a Makefile or Meson's `cpp_std`, `<LanguageStandard>` in a
  `.vcxproj`, `--cxxopt=-std=` in Bazel.
- **Different targets can use different standards.** Check the target you are changing.
- **`gnu++NN` is not `c++NN`.** The `gnu` modes (CMake's default unless `CMAKE_CXX_EXTENSIONS OFF`)
  accept GNU extensions that other compilers reject.

State the standard you found when it matters to the answer, and the compilers the repo supports when
you can see them (CI configuration, presets, documentation).

## 2. Stay inside it

- **Use only what that standard has.** Before using a feature, look it up in the reference file for
  the standard that introduced it. If the repo builds as C++17, nothing from `cpp20.md` onwards is
  available, however natural it would be.
- **A standard is not a compiler.** A feature needs the language mode, a compiler that implements it
  and a standard library that ships it. The tables give the first GCC, Clang and MSVC versions; the
  library tables matter most for C++20 and later, where libstdc++, libc++ and the MSVC library differ.
  When the repo must build on several compilers, the oldest of them decides.
- **Don't raise the standard to get a feature.** That changes what every contributor, every CI job and
  every consumer of the library must have. It is its own task, agreed with the user (section 4).
- **Don't lower the idiom either.** In a C++20 repo, write C++20: concepts instead of `enable_if`,
  `std::span` instead of a pointer and a length. Match the code around you.
- **A newer standard is not a performance change by itself.** The features that change generated
  code (`constexpr` and `consteval` tables, `[[likely]]` in C++20, `[[assume]]` and `std::unreachable`
  in C++23) pay off only where a profile shows the code is hot, and each needs before-and-after
  numbers (`.claude/rules/cpp/hot-path.md`). Changing `-std` can also change library code and ABI: GCC 16
  lists ABI changes in several C++20 components, which it treated as experimental before 16.

## 3. Detect features, don't guess versions

When code must work across standards or compilers, test for the feature, not for a compiler version.

```cpp
// C++17
#if __has_include(<version>)   // __has_include: C++17
#  include <version>           // the library feature-test macros live here (C++20)
#endif

#include <cstddef>

#if defined(__cpp_lib_span) && __cpp_lib_span >= 202002L
#  include <span>
template <typename T>
using view_of = std::span<T>;
#else
template <typename T>
struct view_of {               // minimal stand-in for builds without <span>
    T* data;
    std::size_t size;
};
#endif

#if defined(__cpp_concepts) && __cpp_concepts >= 201907L
#  include <concepts>
template <std::integral T>
constexpr T half(T value) { return value / 2; }
#else
#  include <type_traits>
template <typename T, std::enable_if_t<std::is_integral<T>::value, int> = 0>
constexpr T half(T value) { return value / 2; }
#endif

int main() {
    int numbers[] = {4, 8};
    view_of<int> view{numbers, 2};
    (void)view;
    return half(8) == 4 ? 0 : 1;
}
```

- **Language features** have `__cpp_*` macros predefined by the compiler; **library features** have
  `__cpp_lib_*` macros, available after including `<version>` (C++20) or the feature's own header.
  The macro names and values are in each reference file's tables.
- **Compare the value, not only whether the macro is defined.** A macro's value is raised when the
  feature changes, and a newer value can mean a different interface.
- **On MSVC use `_MSVC_LANG` for the language version.** `__cplusplus` stays `199711L` there unless
  `/Zc:__cplusplus` is given.
- **Keep conditional code out of a library's public headers** where you can: every consumer then
  compiles the same interface. Where it is unavoidable, both branches must give the same ABI.

## 4. Moving a repo to a newer standard

A change of its own, never a side effect. Do it in this order:

1. **Agree the target** with the user, and check that every supported compiler and standard library
   implements what the repo wants from it (the support columns in the reference file).
2. **Read "Deprecated and removed"** in the reference file of each standard you cross, and search the
   code for those constructs first. Removals are compile errors; behaviour changes are not, so read
   that section's notes on changed meaning as well.
3. **Change the standard in one place** (`CMAKE_CXX_STANDARD` or the target property), build with
   warnings as errors on every supported compiler, and fix what breaks without yet adopting new
   features.
4. **Run the whole test suite, and the sanitizer builds.**
5. **Adopt new features afterwards**, in separate changes, where they make the code clearer.

A library that others consume has one more constraint: its public headers set the minimum standard for
every consumer. Raise it only as a deliberate, announced change.

## 5. C++26: working with a draft

- Use a C++26 feature only where the repo already builds as C++26, or the user asks for it.
- Guard every use with its feature-test macro and give a fallback, because names and details were still
  changing in 2026 and support differs widely between compilers (`references/cpp26.md` says what is
  implemented where).
- Say in the answer that the feature comes from a draft standard.

## Reference files

| File | Read it for |
|---|---|
| `references/cpp11.md` | move semantics, lambdas, `auto`, smart pointers, threads and atomics, `constexpr`, variadic templates |
| `references/cpp14.md` | generic lambdas, init-capture, return type deduction, `make_unique`, relaxed `constexpr` |
| `references/cpp17.md` | structured bindings, `if constexpr`, `optional`, `variant`, `string_view`, `<filesystem>`, parallel algorithms |
| `references/cpp20.md` | concepts, ranges, coroutines, modules, `<=>`, `<format>`, `span`, `jthread` |
| `references/cpp23.md` | `expected`, `print`, deducing `this`, `mdspan`, `generator`, new range views, `import std` |
| `references/cpp26.md` | the draft: reflection, contracts, `std::execution`, pack indexing, erroneous behaviour, library hardening |

Each file has the same sections: language features, library features, deprecated and removed, use it
well, examples, sources.

## Related skills

- `.claude/skills/cpp-modern-idioms/SKILL.md`: the everyday idioms, tagged by standard.
- `.claude/skills/cpp-coding-standards/SKILL.md`: the C++ Core Guidelines rules, by number.
- `.claude/skills/cpp-stl/SKILL.md`: what the standard library guarantees, and which library ships a
  newer container, view or utility.
- `.claude/skills/cpp-templates-generic-programming/SKILL.md`: templates, concepts, `constexpr` and
  reflection in depth, with their compiler support.
