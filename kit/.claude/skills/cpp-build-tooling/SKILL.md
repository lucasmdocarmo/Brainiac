---
name: cpp-build-tooling
description: Building C++ projects correctly - target-based CMake, CMakePresets.json, dependencies (find_package, FetchContent, vcpkg manifest mode, Conan 2), installing and exporting a library, warning sets that do not leak into dependencies, hardening flags, sanitizer builds, link-time optimisation, symbol visibility, clang-tidy, clang-format, cppcheck, include-what-you-use, build speed (Ninja, ccache, precompiled headers, unity builds), C++20 modules and import std in CMake, CI job design, and a troubleshooting table for configure, compile and link errors. Use when writing or reviewing CMakeLists.txt, presets, a package manifest, a .clang-tidy or .clang-format file, compiler or linker flags, a CI pipeline, or when a build fails to configure, compile or link.
---

# C++ build tooling

How to configure, build, analyse and package a C++ project so that the result is the same on every
machine and every flag is where it belongs. Facts were checked on 2026-11-26 against the tools' own
documentation: CMake 4.5.1, GCC 16.2, Clang and clang-tidy 23.1, the current Microsoft C++ and vcpkg
documentation, Conan 2.34, ccache 4.14, Ninja 1.13. They were re-checked on 2026-11-30 (Conan 2.35.0
and ccache 4.14.4 were current that day). Each reference file lists its sources.

CMake, JSON, YAML and shell snippets in this skill were checked line by line against that documentation
and the JSON and YAML were parsed for syntax. Most were **not executed**: no CMake or compiler
toolchain is installed where the skill is maintained. The exceptions, configured and built with
Compiler Explorer's CMake 4.4.2 (GCC 16.2 and Clang 23.1) on 2026-11-30, are named in
`references/cmake-targets.md` and `references/warnings-hardening-sanitizers.md`; features that need
CMake 4.5 were checked against its documentation only. The C++ snippets, and the GCC, Clang and MSVC
flag sets, were compiled on GCC 16.2, Clang 23.1 and MSVC 19.51.

The safety rules in `.claude/brainiac/BRAINIAC.md` apply to everything here: no install outside the repo,
no `sudo`, no deleting shared caches, no publishing, and no version-control command without the user's
authorization.

## 1. Find out how the repo builds before changing anything

- **Presets first.** If `CMakePresets.json` exists, `cmake --list-presets` shows the configure presets
  (`cmake --list-presets=all` shows every kind). Use them; do not invent a parallel command line.
- **The minimum CMake version.** `cmake_minimum_required(VERSION ...)` in the top `CMakeLists.txt`
  decides which commands and keywords you may use. Section 4 lists what each version added.
- **The generator.** Ninja and Makefiles are single-configuration: the build type is chosen at
  configure time with `CMAKE_BUILD_TYPE`. Visual Studio, Xcode and Ninja Multi-Config are
  multi-configuration: the build type is chosen at build time with `--config`.
- **The package manager.** `vcpkg.json` (vcpkg manifest mode), `conanfile.txt` or `conanfile.py`
  (Conan), `FetchContent_Declare` calls, or plain `find_package`. Use the one the repo has.
- **The real command lines.** `compile_commands.json` in the build directory shows the flags every
  file gets. It is the authority when the CMake files are hard to follow.

## 2. The commands

With presets (names come from the file):

```bash
cmake --preset dev                      # configure
cmake --build --preset dev              # build
ctest --preset dev                      # test
cmake --workflow --preset dev           # configure + build + test in one go (CMake 3.25+)
```

Without presets:

```bash
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Debug \
      -DCMAKE_COMPILE_WARNING_AS_ERROR=ON -DCMAKE_EXPORT_COMPILE_COMMANDS=ON
cmake --build build --parallel
ctest --test-dir build --output-on-failure --no-tests=error
cmake --install build --prefix "$PWD/out/install"     # always with --prefix, inside the repo
```

- `-S` and `-B` (CMake 3.13+) keep the build out of the source tree. Never configure in the source
  directory: generated files end up next to the sources and are hard to remove.
- `cmake --build <dir> --config Release` and `ctest -C Release` select the configuration on a
  multi-configuration generator. `CMAKE_BUILD_TYPE` is ignored there.
- `cmake --fresh` (3.24+) deletes `CMakeCache.txt` and `CMakeFiles/` and configures from scratch. Use
  it after changing the compiler, the generator or the toolchain file: those are read only on the first
  configure of a build directory.
- `cmake --install` without `--prefix` writes to `CMAKE_INSTALL_PREFIX`, which defaults to a system
  directory. Always pass `--prefix` with a directory inside the repo.

## 3. The rules

1. **Everything belongs to a target.** Sources, include directories, definitions, options, features and
   dependencies are attached with the `target_*` commands and a scope keyword. `PRIVATE` is for building
   the target, `INTERFACE` is for whoever links to it, `PUBLIC` is both.
   Reason: a requirement stated on a target reaches exactly the code that needs it, and travels to
   consumers through `target_link_libraries`.
2. **No directory-scope commands in new code:** `include_directories`, `link_libraries`,
   `add_definitions`, `add_compile_options`, `link_directories`. They apply to every target declared
   afterwards in the directory and below, cannot express what consumers need, and CMake's own
   documentation discourages them. CMake 4.5 can warn about them (`-Wnon-target-directive`).
3. **A project file does not set `CMAKE_CXX_FLAGS`, `CMAKE_BUILD_TYPE`, `CMAKE_CXX_COMPILER` or
   `CMAKE_INSTALL_PREFIX`.** Those belong to whoever builds: the preset, the toolchain file or the
   command line. A project that overwrites them breaks packagers, sanitizer builds and cross-builds.
4. **State the language standard once, and turn extensions off.** Either
   `CMAKE_CXX_STANDARD` + `CMAKE_CXX_STANDARD_REQUIRED ON` + `CMAKE_CXX_EXTENSIONS OFF` set before the
   targets are created, or `target_compile_features(<target> PUBLIC cxx_std_NN)` for a library whose
   headers need at least that standard. Never write `-std=` by hand
   (`references/cmake-targets.md`, and `.claude/rules/cpp/cpp-standard.md`).
5. **Warnings are the project's own business.** Put the warning flags on your own targets as `PRIVATE`
   options. Never put them in a `PUBLIC` or `INTERFACE` scope of a library that others consume, and never
   hard-code `-Werror` or `/WX`: use `CMAKE_COMPILE_WARNING_AS_ERROR` (3.24+), which the person
   building can switch off with `--compile-no-warning-as-error`
   (`references/warnings-hardening-sanitizers.md`).
6. **Dependencies are consumed as targets and are pinned.** Link `Namespace::target`, not a path or a
   variable. Pin every dependency: a commit hash or `URL_HASH` for `FetchContent`, `builtin-baseline`
   for vcpkg, a lockfile for Conan. Mark dependency headers as system headers so their warnings do not
   fail your build (`references/dependencies.md`).
7. **One build directory per configuration.** A sanitizer build, a release build and a debug build
   have different flags and must not share object files. Presets make this the default
   (`references/presets.md`).
8. **`CMakeUserPresets.json` is never committed.** It holds one developer's local paths. Conan also
   generates it.
9. **The gates run on the same flags as the build.** clang-tidy reads `compile_commands.json`, so
   configure with `CMAKE_EXPORT_COMPILE_COMMANDS=ON` on Ninja or Makefiles. Pin the clang-format and
   clang-tidy version the repo uses: results differ between releases
   (`references/static-analysis-and-format.md`).
10. **Measure before speeding a build up.** ccache, precompiled headers and unity builds each have a
    failure mode; `-ftime-trace` (Clang) shows where the time goes
    (`references/build-speed-and-modules.md`).
11. **Measure the configuration that ships.** CMake's `Release` is `-O3 -DNDEBUG` on GCC and Clang,
    `RelWithDebInfo` is `-O2 -g -DNDEBUG`: a profile or latency number from one says little about the
    other. Add debug information and frame pointers to the release flags through a preset when a
    profile is needed, and measure hardening and library checks on the hot path rather than assume
    their cost (`references/cmake-targets.md`, `references/warnings-hardening-sanitizers.md`).
    Optimisation levels, `-march`, LTO and PGO themselves are in
    `.claude/skills/cpp-compilers-codegen/SKILL.md`.

## 4. What each CMake version added

Use nothing newer than the version in `cmake_minimum_required`. Versions are the "Added in version"
lines of the CMake 4.5 documentation.

| CMake | Added |
|---|---|
| 3.1 | `target_sources`, `target_compile_features`, `CMAKE_CXX_STANDARD`, `CMAKE_CXX_STANDARD_REQUIRED`, `CMAKE_CXX_EXTENSIONS` |
| 3.4 | `CMAKE_<LANG>_COMPILER_LAUNCHER` |
| 3.5 | `CMAKE_EXPORT_COMPILE_COMMANDS` |
| 3.6 | `CMAKE_<LANG>_CLANG_TIDY` |
| 3.8 | `CXX_STANDARD 17` |
| 3.9 | `CMAKE_INTERPROCEDURAL_OPTIMIZATION`, `CheckIPOSupported` |
| 3.10 | `CMAKE_<LANG>_CPPCHECK` |
| 3.11 | `FetchContent`; `INTERFACE` items on imported targets |
| 3.12 | `cmake_minimum_required(VERSION <min>...<policy_max>)`, `cmake --build --parallel`, `CXX_STANDARD 20` |
| 3.13 | `cmake -S <src> -B <build>`, `target_link_options` |
| 3.14 | `FetchContent_MakeAvailable` |
| 3.15 | `CMAKE_MSVC_RUNTIME_LIBRARY`, `$<COMPILE_LANG_AND_ID:...>`, MSVC `/W3` no longer added by default (policy CMP0092) |
| 3.16 | `target_precompile_headers`, `UNITY_BUILD` |
| 3.19 | `CMakePresets.json` (schema version 1) |
| 3.20 | build and test presets (schema 2), `ctest --test-dir`, `CXX_STANDARD 23` |
| 3.21 | presets schema 3 (`condition`, `toolchainFile`, `installDir`), `--toolchain`, `--install-prefix`, `PROJECT_IS_TOP_LEVEL` |
| 3.23 | `target_sources(... FILE_SET HEADERS)`, presets schema 4 (`include`) |
| 3.24 | `CMAKE_COMPILE_WARNING_AS_ERROR`, `--compile-no-warning-as-error`, `cmake --fresh`, `FetchContent_Declare(... FIND_PACKAGE_ARGS)` |
| 3.25 | `SYSTEM` for `FetchContent_Declare` and as a target property, workflow presets (schema 6), `CXX_STANDARD 26`, `CMAKE_MSVC_DEBUG_INFORMATION_FORMAT` |
| 3.28 | `FILE_SET CXX_MODULES` (C++20 named modules), `FetchContent_Declare(... EXCLUDE_FROM_ALL)`, presets schema 8 |
| 3.31 | presets schema 10 (`$comment`); a policy version below 3.10 gives a deprecation warning |
| 4.0 | a policy version below 3.5 is an error; `CMAKE_MSVC_RUNTIME_CHECKS` |
| 4.4 | `-Winstall-absolute-destination`; C++20 named modules with clang-cl (not with the Visual Studio generators); presets schema 12 |
| 4.5 | `import std` without the experimental gate; `target_*` commands accept alias targets; `-Wnon-target-directive`; presets schema 13 |

## 5. Review checklist for a CMake project

Top level
- [ ] `cmake_minimum_required(VERSION <min>...<max>)` is the first command, before `project()`, and
      `<min>` matches the newest feature the files really use.
- [ ] `project(<name> VERSION <x.y.z> LANGUAGES CXX)` names the languages. Without `LANGUAGES`, CMake
      enables C and C++ and looks for a C compiler it may not need.
- [ ] The standard is set once; `CMAKE_CXX_STANDARD_REQUIRED` is `ON`; `CMAKE_CXX_EXTENSIONS` is `OFF`.
- [ ] No `CMAKE_CXX_FLAGS`, `CMAKE_BUILD_TYPE`, compiler or install prefix assigned in a `CMakeLists.txt`.
- [ ] Options that only make sense for the top-level project (tests, warnings as errors, sanitizers)
      are guarded with `PROJECT_IS_TOP_LEVEL` (3.21+), so the project behaves when it is a dependency.

Targets
- [ ] Every `target_*` call has a scope keyword, and the scope is right: a header that the public
      headers include is `PUBLIC`; everything else is `PRIVATE`.
- [ ] No `include_directories`, `link_libraries`, `add_definitions`, `link_directories`.
- [ ] Public include directories use `$<BUILD_INTERFACE:...>` and `$<INSTALL_INTERFACE:...>`, or a
      `FILE_SET HEADERS`. No absolute build-machine path can reach an installed package.
- [ ] Each library has an alias `add_library(<ns>::<name> ALIAS <name>)`, and consumers link the
      namespaced name, so a typo is a configure error and not a missing `-l` at link time.
- [ ] No `file(GLOB)` for sources unless the repo has decided to accept that new files need a
      reconfigure.
- [ ] Generator expressions that contain spaces, semicolons or line breaks are quoted.

Warnings, hardening, analysis
- [ ] Warning flags are `PRIVATE` or come from an interface target that is linked `PRIVATE` and is not
      installed. No hard-coded `-Werror` or `/WX`.
- [ ] Compiler-specific flags are guarded by compiler (`$<CXX_COMPILER_ID:...>` or
      `CMAKE_CXX_COMPILER_ID`), so the project still configures on another compiler.
- [ ] Sanitizer flags are on both the compile and the link line, and come from a preset or an option,
      not from a build type that release builds might pick up.
- [ ] `CMAKE_EXPORT_COMPILE_COMMANDS` is on in the development preset; `.clang-tidy` and
      `.clang-format` are in the repo root.

Dependencies and packaging
- [ ] Every dependency is pinned (hash, baseline or lockfile) and consumed as an imported target.
- [ ] Dependency headers are system headers (imported targets are by default; `SYSTEM` for
      `FetchContent`, 3.25+).
- [ ] `install(TARGETS ... EXPORT ...)`, `install(EXPORT ... NAMESPACE ...)`, a package config file and
      a version file exist if the library is meant to be found with `find_package`; destinations come
      from `GNUInstallDirs`.
- [ ] Nothing installs outside a prefix: no absolute `DESTINATION`.

Presets and CI
- [ ] `CMakePresets.json` is committed with a `version` that the minimum CMake supports;
      `CMakeUserPresets.json` is ignored by version control.
- [ ] Each preset has its own `binaryDir`. No secrets and no machine-specific absolute paths in it.
- [ ] CI runs the same presets a developer runs.

## 6. Reference files

| File | Read it for |
|---|---|
| `references/cmake-targets.md` | `cmake_minimum_required` and policies, targets and usage requirements, file sets, the language standard, generator expressions, what not to use, generators and build types with their default flags, installing and exporting a library |
| `references/presets.md` | `CMakePresets.json`: schema versions, the preset kinds, inheritance, macros, a complete example with dev, asan, tsan and release presets |
| `references/dependencies.md` | `find_package`, `FetchContent`, vcpkg manifest mode, Conan 2, how to choose between them |
| `references/warnings-hardening-sanitizers.md` | warning sets for GCC, Clang and MSVC and how to keep them out of dependencies, optimisation and debug levels, LTO, hardening flags, sanitizers, position-independent code, symbol visibility |
| `references/static-analysis-and-format.md` | clang-tidy, clang-format, cppcheck, include-what-you-use |
| `references/build-speed-and-modules.md` | Ninja, ccache, precompiled headers, unity builds, measuring compile time, include hygiene, C++20 modules and `import std`, CI job design |
| `references/troubleshooting.md` | configure, compile and link errors: cause and fix |

## Related skills

- `cpp-standards`: which standard a repo builds with and what each standard has
  (`.claude/skills/cpp-standards/SKILL.md`).
- `cpp-coding-standards`: the C++ Core Guidelines rules that the clang-tidy `cppcoreguidelines-*`
  checks enforce (`.claude/skills/cpp-coding-standards/SKILL.md`).
- `cpp-testing`: registering tests with CTest, test presets, sanitizer and coverage builds
  (`.claude/skills/cpp-testing/SKILL.md`).
- `cpp-compilers-codegen`: what the optimisation, target and floating-point flags do, LTO, PGO,
  BOLT, linkers and binaries (`.claude/skills/cpp-compilers-codegen/SKILL.md`).
- `cpp-debugging`: sanitizers in depth, debug information and core files for release builds
  (`.claude/skills/cpp-debugging/SKILL.md`).
- `cpp-security-hardening`: what each hardening flag protects against and what it costs
  (`.claude/skills/cpp-security-hardening/SKILL.md`).
