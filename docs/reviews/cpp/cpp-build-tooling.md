# Log: cpp-build-tooling

Written in phase 2 (facts checked 2026-11-26); this skill had no log of its own until the final
revision below. Files: `kit/.claude/skills/cpp-build-tooling/SKILL.md` and seven files under
`references/`. The single starter `.clang-tidy` that `references/static-analysis-and-format.md`
points to lives in `code-reviewer-cpp/assets/` and is logged in `docs/reviews/code-reviewer-cpp.md`.

## Final revision (2026-11-30)

Second, independent pass: every file read in full; the version-sensitive claims re-checked against
the current documentation (CMake 4.5.1, Clang/clang-tidy/clang-format 23.1, GCC 16.2 and the GCC 15
and 16 release notes, Microsoft Learn, vcpkg on Microsoft Learn, Conan 2.35.0, ccache 4.14.4) and,
new in this pass, the CMake snippets that do not need 4.5 executed with Compiler Explorer's CMake
4.4.2 (its `cmake` endpoint configures and builds a project; generator Unix Makefiles).

### Changes

| File | Was | Now | Source |
|---|---|---|---|
| `references/cmake-targets.md` | "WRONG: the semicolon in the list splits the expression into two broken arguments" for an unquoted `$<$<CXX_COMPILER_ID:GNU>:-Wall;-Wextra>` in `target_compile_options` | the quoting rule kept, with the measured behaviour: in a custom command the unquoted expression is cut and printed literally (`U:$<1:-Wall -Wextra>`); in `target_compile_options` the pieces join up again in the `COMPILE_OPTIONS` list and the flags were applied, an accident of that command. The wrong claim was the most important error found | CMake manual `cmake-generator-expressions(7)`, "Whitespace And Quoting" ("may result in the expression being split"); four configure-and-build runs on CMake 4.4.2 with GCC 16.2 |
| `references/cmake-targets.md` | alias targets: "cannot be modified before CMake 4.5" | adds the 4.4.2 error text "target_compile_definitions can not be used on an ALIAS target" and the 4.5 release-note source | CMake 4.5 release notes; CMake 4.4.2 run |
| `references/cmake-targets.md` | file-set include directories and the default flag table from the documentation and CMake's modules only | both confirmed by running: `INCLUDE_DIRECTORIES` and `INTERFACE_INCLUDE_DIRECTORIES` of a `PUBLIC` `HEADERS` file set; `CMAKE_CXX_FLAGS_<CONFIG>` printed for GCC 16.2 and Clang 23.1 (`-g`; `-O3 -DNDEBUG`; `-O2 -g -DNDEBUG`; `-Os -DNDEBUG`) | CMake 4.4.2 runs |
| `references/cmake-targets.md` | `Release` and `RelWithDebInfo` differ in `-O` level (no consequence drawn) | adds the hot-path consequence: a profile of `RelWithDebInfo` measures another binary; add `-g` and frame pointers to the release flags through a preset | same table |
| `references/warnings-hardening-sanitizers.md` | `_GLIBCXX_ASSERTIONS` "In GCC 16 it is defined automatically at `-O0`" | since GCC 15, without optimisation; `-D_GLIBCXX_NO_ASSERTIONS` turns it off | gcc.gnu.org/gcc-15/changes.html ("Debug assertions are now enabled by default for unoptimized builds"); measured on GCC 16.2 at `-O0` and `-O2` |
| `references/warnings-hardening-sanitizers.md` | `-fhardened` listed `_FORTIFY_SOURCE=3` without condition | adds "with a glibc older than 2.35 it uses `_FORTIFY_SOURCE=2`", as `cpp-security-hardening` already said | GCC 16.2 manual, Instrumentation Options |
| `references/warnings-hardening-sanitizers.md` | no hot-path guidance on hardening | short paragraph: what each check costs per call, measure the release build with and without them on the tail, pointers to `cpp-security-hardening` for coverage, the MSVC STL mode and sourced cost figures | kit mandate (REVISE item 7); the security skill's files |
| `references/build-speed-and-modules.md` | "libstdc++ defines `_GLIBCXX_ASSERTIONS` by default only without optimisation (GCC 16)" | "(GCC 15 and later)" | as above |
| `references/dependencies.md` | "a manifest with neither a baseline nor a configured registry is installed without any version information" | the reference's rule: `builtin-baseline` is required for a top-level manifest that uses versioning without a `default-registry`; without a baseline the manifest records no port versions | learn.microsoft.com/vcpkg/reference/vcpkg-json |
| `references/dependencies.md` | "vcpkg has the triplet variable `VCPKG_CHAINLOAD_TOOLCHAIN_FILE`" for using your own toolchain | the CMake cache variable for the project; the triplet variable of the same name in a custom triplet for the ports | learn.microsoft.com/vcpkg/users/buildsystems/cmake-integration |
| `references/presets.md` | schema 12 row without the new `warnings`/`errors` fields | adds `uninitialized`, `unusedCli`, `installAbsoluteDestination` | `cmake-presets(7)`, 4.5.1 |
| `references/static-analysis-and-format.md` | "a new option together with the value chosen for it in the `LLVM` preset" | names it: `AllowShortRecordOnASingleLine`, `EmptyAndAttached` for LLVM style | Clang 23.1 release notes, clang-format section |
| `references/troubleshooting.md` | C++20 ABI note pointed to `cpp-standards/SKILL.md` | points to `cpp-standards/references/cpp20.md`, where the statement is | the file |
| `SKILL.md` | "they were **not executed**" | says which snippets were executed on CMake 4.4.2 and that 4.5-only features were checked in the documentation; re-check date with Conan 2.35.0 and ccache 4.14.4 | this log |
| `SKILL.md` | section 4 had no 4.4 row; 4.5 row without the new diagnostic | 4.4: `-Winstall-absolute-destination`, modules with clang-cl (not the Visual Studio generators), presets 12; 4.5: `-Wnon-target-directive` added | CMake 4.4 and 4.5 release notes; `cmake-cxxmodules(7)` |
| `SKILL.md` | ten rules, none about measuring release builds | rule 11: measure the configuration that ships (`Release` `-O3` against `RelWithDebInfo` `-O2`), hardening cost measured on the hot path, pointer to `cpp-compilers-codegen` | as above |
| `SKILL.md` | related skills: `cpp-standards`, `cpp-coding-standards` | adds `cpp-testing`, `cpp-compilers-codegen`, `cpp-debugging`, `cpp-security-hardening`, all by path | `eng/check-kit.sh` |

### Re-verified and found correct (in bulk)

- CMake 4.5.1 documentation: `cmake_minimum_required` (policy version from `<policy_max>`, error
  below 3.5 from 4.0, warning below 3.10 from 3.31, discouraged inside a function);
  `cmake-presets(7)` schema table 1 to 13, inheritance rules, `null` in `cacheVariables`, name
  uniqueness per kind, workflow step rules, `CTEST_NO_TESTS_ACTION` over `noTestsAction` and `jobs`
  over `CTEST_PARALLEL_LEVEL`; `CMAKE_EXPORT_COMPILE_COMMANDS` and `<LANG>_COMPILER_LAUNCHER` (Makefile
  and Ninja generators only); `<LANG>_CLANG_TIDY` (the 3.25 `-p` behaviour, `SKIP_LINTING` 3.27);
  `UNITY_BUILD` (projects should not set it, which sources are not combined, module sources excluded);
  `install()` (`FILE_SET` required for exported targets with public file sets, default destinations,
  `CXX_MODULES_BMI`, absolute destinations and the 4.4 diagnostic); `FetchContent` (`FIND_PACKAGE_ARGS`
  last and without `REQUIRED`, `OVERRIDE_FIND_PACKAGE` not with it, `SYSTEM` 3.25, `EXCLUDE_FROM_ALL`
  3.28, commit-hash advice, disconnected modes, `OPT_IN` default, first declaration wins,
  `${CMAKE_BINARY_DIR}/_deps`); `find_package` (search order, `.cps` names); `SYSTEM` property
  (true for imported targets, 3.25); `FindThreads`; `cmake-cxxmodules(7)` (generator and compiler
  lists, header units unsupported, `import std` in 4.5 with its limits and the Ubuntu note).
- CMake 4.5 release notes: `-Wnon-target-directive`, `-Wstrict`, alias targets in `target_*`, `import
  std` for C++20 and later with scanning on, `CMAKE_CXX_STDLIB_MODULES_JSON`, presets 13.
- Clang 23.1: clang-tidy `--header-filter` default `.*`, negative globs ignored in `NOLINT`,
  `--explain-config`; clang-format `Standard` values `c++03` to `c++26`, `Latest`, `Auto`;
  `BasedOnStyle` list; `.clang-format-ignore`; Clang rejects `-Wduplicated-cond`,
  `-Wduplicated-branches`, `-Wlogical-op`, `-Wuseless-cast` with `-Werror` (measured).
- GCC 16.2 manual and release notes: `-fhardened` list and "not overridden" rule, `-fprofile-update`,
  sanitizer combinations. glibc `feature_test_macros(7)`: `_FORTIFY_SOURCE=3` needs GCC 12 or Clang 9
  and glibc 2.33.
- Microsoft Learn: `/fsanitize=address` (16.9, x86 and x64, not with `/RTC`, `/ZI`, incremental
  linking); `/external` (needs `/external:Wn`, otherwise the other options are ignored with D9007;
  non-experimental from 16.10).
- ccache 4.14.4 manual: precompiled headers (`pch_defines,time_macros`, `-fpch-preprocess` for GCC,
  `-fno-pch-timestamp` for Clang, fallback), "does currently not support standard C++20 modules".
- Conan 2.35.0 documentation: `CMakeUserPresets.json` generated with a layout and not overwritten
  when Conan did not write it, schema 3 and 4, option values in profiles recommended, automatic use
  of `conan.lock`.
- Release feeds: Conan 2.35.0 (2026-11-30), ccache 4.14.4, Ninja 1.13.2, mold 3.0.0, Cppcheck 2.22.0.
- Consistency with FACTS.md: `import std` in CMake from 4.5; static library + unexported `PRIVATE`
  link + `install(EXPORT)` fails at generate time; CTest's empty-run message; Cppcheck exit status;
  clang-format gate options. All agree; `_GLIBCXX_SANITIZE_VECTOR` and the sanitizer rules agree with
  `cpp-debugging`.

### Compiled and executed on 2026-11-30

- C++ blocks: `warnings-hardening-sanitizers.md` (1), `static-analysis-and-format.md` (1),
  `build-speed-and-modules.md` (2: the PImpl program on GCC 16.2 and Clang 23.1 with libc++; the
  module interface unit with GCC 16.2 `-fmodules`, Clang 23.1 `-x c++-module`, MSVC 19.51
  `/interface /TP`). GCC 16.2, Clang 23.1 and MSVC 19.51 with warnings as errors; programs run on
  GCC and Clang: 0 failures.
- CMake (Compiler Explorer, CMake 4.4.2): the geometry project of `cmake-targets.md` without its
  `tests` directory, with the warning function, the generator-expression variable, the install and
  export rules, `configure_package_config_file`, `write_basic_package_version_file`,
  `include(CTest)` and `check_ipo_supported`, built in `Release` with
  `CMAKE_COMPILE_WARNING_AS_ERROR=ON` on GCC 16.2 and Clang 23.1 (configure, generate and build
  succeeded; `BUILD_TESTING` ON; IPO supported); the `GenerateExportHeader` and
  `POSITION_INDEPENDENT_CODE`/`check_pie_supported` snippets (macro names `GEOMETRY_EXPORT`,
  `GEOMETRY_NO_EXPORT`, `GEOMETRY_DEPRECATED`, tests on `geometry_EXPORTS` and
  `GEOMETRY_STATIC_DEFINE`; `-fvisibility=hidden -fvisibility-inlines-hidden`; `-fPIE` and
  `-fPIE -pie`); the alias and quoting probes in the change table.
- Not executed: presets, `ctest`, `cmake --install`, vcpkg, Conan, clang-tidy, clang-format,
  cppcheck, IWYU and shell commands (no such tools where the kit is maintained; Compiler Explorer's
  CMake endpoint only configures and builds), and everything that needs CMake 4.5.

### Unconfirmed

None. The JSON presets and the vcpkg and Conan files are checked against their manuals and schemas
only, as the files say.

### For the coordinator

- No disagreement found with files outside this skill beyond what is fixed here.
