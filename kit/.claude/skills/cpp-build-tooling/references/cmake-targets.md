# Target-based CMake

Everything here was checked against the CMake 4.5.1 documentation. The small project below (without its `tests`
directory), the warning function, the install and export rules, the default flags table and the
quoting example were configured and built
with Compiler Explorer's CMake 4.4.2 on GCC 16.2 and Clang 23.1 on 2026-11-30 (see the note at the
top of `SKILL.md`); what needs 4.5 was checked against the documentation only.

## A complete small project

A library with public headers, an executable that uses it, and tests. It needs CMake 3.25.

```cmake
cmake_minimum_required(VERSION 3.25...4.5)

project(geometry VERSION 1.2.0 LANGUAGES CXX)

# The standard, once, before any target is created. Only when this is the top-level
# project: as a dependency, the consumer's settings stay in force.
if(PROJECT_IS_TOP_LEVEL)
  set(CMAKE_CXX_STANDARD 20)
  set(CMAKE_CXX_STANDARD_REQUIRED ON)
  set(CMAKE_CXX_EXTENSIONS OFF)
endif()

add_library(geometry)
add_library(geometry::geometry ALIAS geometry)

target_sources(geometry
  PRIVATE
    src/area.cpp
    src/detail/rounding.hpp
  PUBLIC
    FILE_SET HEADERS
    BASE_DIRS include
    FILES include/geometry/area.hpp
)

# The public headers need at least C++20, so consumers must compile as C++20 or later.
target_compile_features(geometry PUBLIC cxx_std_20)

target_include_directories(geometry PRIVATE src)

add_executable(geometry_cli app/main.cpp)
target_link_libraries(geometry_cli PRIVATE geometry::geometry)

if(PROJECT_IS_TOP_LEVEL)
  include(CTest)                 # defines the BUILD_TESTING option; calls enable_testing() when it is on
  if(BUILD_TESTING)
    add_subdirectory(tests)
  endif()
endif()
```

## `cmake_minimum_required` and the policy version

```cmake
cmake_minimum_required(VERSION 3.25...4.5)
```

- It must be the first command of the top-level `CMakeLists.txt`, before `project()`: `project()`
  behaves according to the policies in force when it runs.
- `<min>` (here 3.25) is a hard requirement: an older CMake stops with an error.
- It also sets the **policy version**. A policy is a switch between an old and a new behaviour of
  CMake. Every policy introduced up to the policy version is set to `NEW`; later ones stay unset, which
  means the old behaviour, sometimes with a warning.
- With `<min>...<policy_max>` (CMake 3.12+) the policy version is `<policy_max>`, which may be
  newer than the running CMake. So `3.25...4.5` says "needs 3.25, tested with the new behaviours up to
  4.5". It does not forbid a newer CMake. A CMake older than 3.12 ignores the `...<policy_max>`
  part.
- CMake 4.0 and later reject a policy version below 3.5. CMake 3.31 and later warn below 3.10. A repo
  with `cmake_minimum_required(VERSION 2.8)` therefore does not configure with CMake 4 until the line
  is raised.
- Do not call it inside a function: the documentation discourages it because some effects stay in the
  function scope and others do not.

Choose `<min>` as the newest version whose features the files use (table in `SKILL.md`, section 4), not
the version installed on your machine.

## `project()`

```cmake
project(geometry VERSION 1.2.0 LANGUAGES CXX)
```

- `LANGUAGES CXX` enables only C++. With no language given, CMake enables both C and C++, and
  configuration fails on a machine without a C compiler.
- `VERSION` sets `PROJECT_VERSION` and its components, used later by the package version file.
- The toolchain file, the compiler and the initial flags are read during the first `project()` call.
  Variables meant to influence them must be set before it (or, better, in a preset).
- `PROJECT_IS_TOP_LEVEL` (3.21+) is true when this `project()` is the top-level one. Use it to keep
  tests, install rules that are only for development, and strict settings out of the way when the
  project is consumed with `add_subdirectory` or `FetchContent`.

## Targets

| Command | Creates |
|---|---|
| `add_executable(name ...)` | an executable |
| `add_library(name STATIC ...)` | an archive of object files |
| `add_library(name SHARED ...)` | a shared library (`.so`, `.dylib`, `.dll`) |
| `add_library(name ...)` with no type | `STATIC` or `SHARED` according to `BUILD_SHARED_LIBS`; the choice is left to whoever builds |
| `add_library(name OBJECT ...)` | object files only, no archive |
| `add_library(name INTERFACE)` | nothing on disk: a carrier of usage requirements (header-only libraries, shared option sets) |
| `add_library(ns::name ALIAS name)` | a second, read-only name for an existing target |

**Alias targets.** Give every library an alias with a namespace and link to that name everywhere.
CMake treats a name containing `::` as a target name and reports an error at configure time when no
such target exists (policy CMP0028); a plain name that is not a target is passed to the linker as
`-lname` and fails much later. The alias also makes in-tree use look the same as use after
`find_package`. An alias cannot be modified before CMake 4.5 (CMake 4.4.2 stops with
"target_compile_definitions can not be used on an ALIAS target"); from 4.5 the `target_*` commands
accept an alias and operate on the real target (4.5 release notes).

## Usage requirements: `PRIVATE`, `PUBLIC`, `INTERFACE`

Every `target_*` command takes a scope keyword. It decides two things: whether the item is used to
build the target, and whether it is passed on to targets that link to it.

| Keyword | Used to build the target | Passed to consumers | Property filled |
|---|---|---|---|
| `PRIVATE` | yes | no | `X` |
| `INTERFACE` | no | yes | `INTERFACE_X` |
| `PUBLIC` | yes | yes | both |

`target_link_libraries(app PRIVATE lib)` makes `app` link `lib` and gives `app` everything in `lib`'s
`INTERFACE_*` properties: include directories, definitions, options, features and `lib`'s own `PUBLIC`
and `INTERFACE` dependencies, transitively.

How to choose the scope for a dependency of a library:

- The dependency's headers are included by the library's **public headers**: `PUBLIC`.
- Only the library's source files use it: `PRIVATE`.
- The library is header-only (`INTERFACE` library): `INTERFACE`.

The same test applies to include directories and definitions. A definition that changes the layout of
a type declared in a public header must be `PUBLIC`: otherwise the library and its consumers compile
different definitions of the same type, which is a one-definition-rule violation.

The signature without a keyword, `target_link_libraries(app lib)`, makes dependencies transitive by
default. Do not use it; always write the keyword.

```cmake
target_link_libraries(geometry
  PUBLIC  fmt::fmt            # geometry/area.hpp includes <fmt/format.h>
  PRIVATE Threads::Threads    # used only in src/
)
target_compile_definitions(geometry PRIVATE GEOMETRY_BUILDING=1)
target_compile_options(geometry PRIVATE $<$<CXX_COMPILER_ID:MSVC>:/utf-8>)
```

## Sources and header file sets

`target_sources` (3.1+) adds files to a target. Relative paths are relative to the current source
directory (CMake 3.13+, policy CMP0076). List sources explicitly: a `file(GLOB)` is evaluated at
configure time, so a new file is not built until CMake runs again.

A **file set** (3.23+) groups headers with a base directory:

```cmake
target_sources(geometry
  PUBLIC
    FILE_SET HEADERS
    BASE_DIRS include
    FILES include/geometry/area.hpp include/geometry/shapes.hpp
)
```

- For a `PUBLIC` or `INTERFACE` file set of type `HEADERS`, each base directory is added to the
  target's `INTERFACE_INCLUDE_DIRECTORIES` wrapped in `$<BUILD_INTERFACE:...>`; for `PRIVATE` or
  `PUBLIC` it is added to `INCLUDE_DIRECTORIES` as well. No separate `target_include_directories` is
  needed for it. (Measured with the project above on CMake 4.4.2: the `PUBLIC` set's `include`
  directory appeared in both properties and as `-I` on the library's and the consumer's compile
  lines.)
- `install(TARGETS ... FILE_SET HEADERS)` installs the files under the include destination and keeps
  the directory structure below the base directory: `include/geometry/area.hpp` with base directory
  `include` installs as `<prefix>/include/geometry/area.hpp`.
- The default file set is named after its type (`HEADERS`), so `TYPE` can be left out. Other names
  must not start with a capital letter or underscore and need `TYPE`.
- File sets of type `CXX_MODULES` (3.28+) hold C++20 module interface units
  (`build-speed-and-modules.md`).

## Include directories without file sets

```cmake
target_include_directories(geometry
  PUBLIC
    $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/include>
    $<INSTALL_INTERFACE:${CMAKE_INSTALL_INCLUDEDIR}>
  PRIVATE
    ${CMAKE_CURRENT_SOURCE_DIR}/src
)
```

- `$<BUILD_INTERFACE:...>` applies when the target is used from the same build tree (or exported with
  `export()`); `$<INSTALL_INTERFACE:...>` applies in the files written by `install(EXPORT)`.
- Inside `BUILD_INTERFACE` use absolute paths: relative ones are not converted. Inside
  `INSTALL_INTERFACE` a relative path is relative to the install prefix, which keeps the installed
  package relocatable.
- Without the two expressions, the absolute source path of the build machine would be written into the
  installed package, which then works only on that machine.
- `SYSTEM` marks the directories as system include directories for the compiler, which on GCC, Clang
  and MSVC (with its `/external` options) suppresses warnings from headers found there. System
  directories are searched after normal ones regardless of the order given.

## The language standard

Two mechanisms, with different meanings:

| | `CMAKE_CXX_STANDARD` (property `CXX_STANDARD`) | `target_compile_features(t PUBLIC cxx_std_20)` |
|---|---|---|
| Meaning | build this target with this standard | this target needs at least this standard |
| Reaches consumers | no | yes, with `PUBLIC` or `INTERFACE` |
| If the compiler lacks it | silently uses an older standard unless `CXX_STANDARD_REQUIRED` is `ON` | configure error |
| Typical use | the top-level project decides the standard for its own targets | a library states what its headers require |

```cmake
set(CMAKE_CXX_STANDARD 20)             # initialises CXX_STANDARD of targets created afterwards
set(CMAKE_CXX_STANDARD_REQUIRED ON)    # no silent fallback to an older standard
set(CMAKE_CXX_EXTENSIONS OFF)          # -std=c++20, not -std=gnu++20
```

- The three variables only initialise properties of targets created **after** they are set. Set them
  before the first `add_library` or `add_executable`.
- `CMAKE_CXX_EXTENSIONS OFF` matters: with extensions on, GCC and Clang compile as `gnu++NN` and accept
  code that other compilers reject. Since CMake 3.22 (policy CMP0128) the default is the compiler's own
  default, which for GCC and Clang is extensions on.
- `cxx_std_NN` asks for "at least NN": if the compiler's default is already newer, CMake may add no
  `-std=` flag at all, and the target is then built with that newer standard. When the exact standard
  matters, set `CXX_STANDARD` as well.
- A `PUBLIC` or `INTERFACE` `cxx_std_NN` applies to the target's dependents too: CMake makes sure
  they are compiled in a mode of at least that standard.
- Accepted `CXX_STANDARD` values: 98, 11, 14, 17 (3.8+), 20 (3.12+), 23 (3.20+), 26 (3.25+).
- Never add `-std=...` or `/std:...` through `target_compile_options` or `CMAKE_CXX_FLAGS`: CMake does
  not know about it, may add its own conflicting flag, and consumers are not told.

## Options and definitions

```cmake
target_compile_definitions(geometry PRIVATE GEOMETRY_TRACE=0)      # no -D prefix
target_compile_options(geometry PRIVATE -fno-rtti)                  # one flag per argument
target_link_options(geometry PRIVATE LINKER:--no-undefined)         # 3.13+; LINKER: adapts to the driver
```

- Options are passed in the order given and are de-duplicated. A flag with a separate argument must be
  written with the `SHELL:` prefix so the pair survives de-duplication:
  `target_compile_options(t PRIVATE "SHELL:-include config.h")`.
- A raw option only one compiler understands needs a guard (`$<CXX_COMPILER_ID:...>` or an `if()` on
  `CMAKE_CXX_COMPILER_ID`). Compiler ids to know: `GNU`, `Clang`, `AppleClang`, `MSVC`. Clang with the
  MSVC-style command line (clang-cl) has the id `Clang` and
  `CMAKE_CXX_COMPILER_FRONTEND_VARIANT` equal to `MSVC`.
- Prefer CMake's own abstractions to raw flags where they exist: `POSITION_INDEPENDENT_CODE`,
  `INTERPROCEDURAL_OPTIMIZATION`, `CXX_VISIBILITY_PRESET`, `MSVC_RUNTIME_LIBRARY`,
  `COMPILE_WARNING_AS_ERROR`, `CXX_STANDARD`. CMake then chooses the right spelling for each compiler
  and puts it on the compile and the link line as needed.

## Generator expressions

`$<...>` expressions are not evaluated when the `CMakeLists.txt` is read. They are stored as text and
evaluated when the build system is generated, once per configuration. Consequences:

- `message("$<CONFIG>")` prints the literal text. `if($<CONFIG:Debug>)` does not work: `if()` runs at
  configure time.
- They are the only correct way to make a setting depend on the configuration with a
  multi-configuration generator, where `CMAKE_BUILD_TYPE` is empty.
- They work only in properties and commands whose documentation says so.

The ones used most:

| Expression | Value |
|---|---|
| `$<CONFIG:Debug>` | `1` in the Debug configuration, else `0` |
| `$<CXX_COMPILER_ID:GNU,Clang>` | `1` if the C++ compiler id is in the list (a list is accepted from 3.15) |
| `$<COMPILE_LANG_AND_ID:CXX,GNU,Clang>` | `1` for C++ sources compiled by one of the listed compilers (3.15+) |
| `$<condition:text>` | `text` if `condition` is `1`, empty if `0` |
| `$<IF:cond,a,b>` | `a` or `b` |
| `$<AND:...>`, `$<OR:...>`, `$<NOT:...>` | logic on `0`/`1` |
| `$<BUILD_INTERFACE:...>`, `$<INSTALL_INTERFACE:...>` | content for use from the build tree or from the installed package |
| `$<TARGET_FILE:tgt>` | full path of the target's binary |
| `$<TARGET_PROPERTY:tgt,prop>` | a property of a target |

**Quoting.** An unquoted argument is split at spaces, semicolons and line breaks before the expression
is seen. The CMake manual ("Whitespace And Quoting") says to quote an expression that contains any of
them, because the pieces may no longer be recognised as a generator expression. Whether they are
depends on the command, which is why the rule is to quote every time:

```cmake
# Quoted: one argument; the result is a list of two options.
target_compile_options(geometry PRIVATE "$<$<CXX_COMPILER_ID:GNU>:-Wall;-Wextra>")

# Clearer: name the condition, keep each expression on one line.
set(is_gnu_like "$<CXX_COMPILER_ID:GNU,Clang,AppleClang>")
target_compile_options(geometry PRIVATE "$<${is_gnu_like}:-Wall;-Wextra>")

# Unquoted in a custom command, the expression is cut into two arguments and is not evaluated:
# with CMake 4.4.2 this printed the literal text "U:$<1:-Wall -Wextra>" in a Release build.
set(is_release "$<CONFIG:Release>")
add_custom_target(show_flags ALL COMMAND echo U:$<${is_release}:-Wall;-Wextra> COMMAND_EXPAND_LISTS VERBATIM)
```

The same unquoted expression given to `target_compile_options` happened to work in that test (the
command appends the pieces to the `COMPILE_OPTIONS` list, where they join up again): an accident of
one command, not something to rely on. Do not break one expression across lines with indentation:
the line breaks split it too. Build it from named variables instead. A path with spaces inside an
expression needs the same quoting.

## What not to use, and why

| Avoid | Why | Use |
|---|---|---|
| `include_directories()` | applies to every target in the directory and below; cannot express what consumers need; discouraged by CMake's documentation | `target_include_directories()` or a file set |
| `link_libraries()` | same, for link dependencies | `target_link_libraries()` |
| `add_definitions()` | directory-wide; documented as superseded | `target_compile_definitions()` |
| `add_compile_options()` in a library project | reaches every target declared afterwards, including dependencies added with `add_subdirectory` or `FetchContent` | `target_compile_options()` |
| `link_directories()` | makes the linker search by name; the wrong library can be picked up | link an imported target or a full path |
| `set(CMAKE_CXX_FLAGS ...)` in a project file | overwrites or pollutes what the user, the preset or the toolchain file set; applies to every target including dependencies; is a plain string with no per-compiler guard | target commands; presets for whole-build flags |
| `set(CMAKE_BUILD_TYPE ...)` in a project file | overrides the user's choice and means nothing with multi-configuration generators | presets or the command line |
| `-std=`, `-fPIC`, `-flto`, `/MD` written as raw options | CMake has properties for them and applies them consistently | the properties listed above |
| `file(GLOB ...)` for sources | new files are not noticed until a reconfigure | list the files |
| `target_link_libraries(a b)` without a keyword | everything becomes transitive | add the scope keyword |

CMake 4.5 added a diagnostic category for directory-scope commands that have a target-level
counterpart; `cmake -Wnon-target-directive` turns it on.

## Generators, build types and default flags

A **single-configuration** generator (Ninja, Unix Makefiles) fixes the build type at configure time:

```bash
cmake -S . -B build/release -G Ninja -DCMAKE_BUILD_TYPE=Release
cmake --build build/release
```

A **multi-configuration** generator (Visual Studio, Xcode, Ninja Multi-Config) generates all
configurations and chooses at build time:

```bash
cmake -S . -B build -G "Ninja Multi-Config"
cmake --build build --config Release
ctest --test-dir build -C Release
```

- On a single-configuration generator `CMAKE_BUILD_TYPE` is often an empty string by default. An
  empty build type adds none of the per-configuration flags below: no optimisation, no debug
  information, no `NDEBUG`. Always set it.
- On a multi-configuration generator `CMAKE_BUILD_TYPE` is not used; the list of configurations is
  `CMAKE_CONFIGURATION_TYPES`. Code that tests `CMAKE_BUILD_TYPE` in an `if()` is wrong there: use
  `$<CONFIG:...>`.
- The global property `GENERATOR_IS_MULTI_CONFIG` tells the two kinds apart.

Default per-configuration flags, from CMake 4.5.1's own compiler modules
(`Modules/Compiler/GNU.cmake`, which Clang shares, and `Modules/Platform/Windows-MSVC.cmake`). They are
the initial values of `CMAKE_CXX_FLAGS_<CONFIG>`; the GCC and Clang column was also printed by CMake
4.4.2 with GCC 16.2 and Clang 23.1:

| Build type | GCC and Clang | MSVC (`cl`) |
|---|---|---|
| `Debug` | `-g` | `/Ob0 /Od` |
| `Release` | `-O3 -DNDEBUG` | `/O2 /Ob2 /DNDEBUG` |
| `RelWithDebInfo` | `-O2 -g -DNDEBUG` | `/O2 /Ob1 /DNDEBUG` |
| `MinSizeRel` | `-Os -DNDEBUG` | `/O1 /Ob1 /DNDEBUG` |

Notes on the table:

- `Release` is `-O3` on GCC and Clang but `RelWithDebInfo` is `-O2`: the two are not the same code
  with and without symbols. A profile or a latency measurement of `RelWithDebInfo` is a measurement
  of a different binary. To profile the code that ships, keep the release optimisation and add
  `-g` (and `-fno-omit-frame-pointer` for frame-pointer stack walking) through a preset
  (`presets.md`), and compare like with like.
- All three optimised configurations define `NDEBUG`, so `assert` is compiled out in
  `RelWithDebInfo` too.
- For MSVC, CMake adds more through separate settings when the matching policies are `NEW`, which they
  are with a policy version of 4.0 or later: the runtime library (`/MDd` in Debug, `/MD` otherwise;
  `CMAKE_MSVC_RUNTIME_LIBRARY`, 3.15+), debug information (`/Zi` in Debug and RelWithDebInfo;
  `CMAKE_MSVC_DEBUG_INFORMATION_FORMAT`, 3.25+) and run-time checks (`/RTC1` in Debug;
  `CMAKE_MSVC_RUNTIME_CHECKS`, 4.0+). With older policy versions the same flags appear inside
  `CMAKE_CXX_FLAGS_<CONFIG>` instead.
- MSVC also gets `/DWIN32 /D_WINDOWS /EHsc` in `CMAKE_CXX_FLAGS`. `/W3` is added only when policy
  CMP0092 is not `NEW` (policy version below 3.15), and `/GR` only when CMP0117 is not `NEW` (below
  3.20).
- The environment variable `CXXFLAGS` is read once, on the first configure, into `CMAKE_CXX_FLAGS`.

## Installing and exporting a library

The goal: after `cmake --install`, another project can write `find_package(geometry 1.2 REQUIRED)` and
`target_link_libraries(app PRIVATE geometry::geometry)`.

```cmake
include(GNUInstallDirs)
include(CMakePackageConfigHelpers)

install(TARGETS geometry
  EXPORT geometryTargets
  FILE_SET HEADERS            # installs the public headers under ${CMAKE_INSTALL_INCLUDEDIR}
)

install(EXPORT geometryTargets
  NAMESPACE geometry::
  DESTINATION ${CMAKE_INSTALL_LIBDIR}/cmake/geometry
)

configure_package_config_file(
  cmake/geometryConfig.cmake.in
  ${CMAKE_CURRENT_BINARY_DIR}/geometryConfig.cmake
  INSTALL_DESTINATION ${CMAKE_INSTALL_LIBDIR}/cmake/geometry
)

write_basic_package_version_file(
  ${CMAKE_CURRENT_BINARY_DIR}/geometryConfigVersion.cmake
  VERSION ${PROJECT_VERSION}
  COMPATIBILITY SameMajorVersion
)

install(FILES
  ${CMAKE_CURRENT_BINARY_DIR}/geometryConfig.cmake
  ${CMAKE_CURRENT_BINARY_DIR}/geometryConfigVersion.cmake
  DESTINATION ${CMAKE_INSTALL_LIBDIR}/cmake/geometry
)
```

`cmake/geometryConfig.cmake.in`:

```cmake
@PACKAGE_INIT@

include(CMakeFindDependencyMacro)
find_dependency(fmt)          # one line for each PUBLIC dependency found with find_package

include("${CMAKE_CURRENT_LIST_DIR}/geometryTargets.cmake")

check_required_components(geometry)
```

What each part does:

- `GNUInstallDirs` defines `CMAKE_INSTALL_BINDIR`, `CMAKE_INSTALL_LIBDIR`, `CMAKE_INSTALL_INCLUDEDIR`
  as relative paths (`lib` or `lib64` and so on). Use them for every destination so packagers can
  change the layout. When no destination is given for executables, libraries and header file sets,
  `install(TARGETS)` takes it from these variables, with `bin`, `lib` and `include` as fallbacks.
- `install(TARGETS ... EXPORT name)` records the targets in an export set. If the target has `PUBLIC`
  or `INTERFACE` file sets, each must be named with a `FILE_SET` argument in this call.
- `install(EXPORT name NAMESPACE ns::)` writes `<name>.cmake`, which recreates the targets as imported
  targets with the namespace in front. Choose the namespace so the imported name equals the alias used
  in the build tree.
- `configure_package_config_file` produces the file `find_package` loads. `@PACKAGE_INIT@` expands to
  helper code that makes the package relocatable. A config file must call `find_dependency` for each
  dependency that appears in the exported targets' link interface, because consumers need those
  targets to exist.
- `write_basic_package_version_file` lets `find_package(geometry 1.2)` accept or reject the installed
  version. `COMPATIBILITY` is `AnyNewerVersion`, `SameMajorVersion`, `SameMinorVersion` (3.11+) or
  `ExactVersion`; pick the one that matches the library's versioning promise. Add `ARCH_INDEPENDENT`
  (3.14+) for a header-only library.
- Use only relative destinations. An absolute destination does not work with `--prefix`; CMake 4.4
  and later can warn about one (`-Winstall-absolute-destination`).

**Installing, the kit's way.** Always into a prefix inside the repo, never with elevated rights:

```bash
cmake --build build/release
cmake --install build/release --prefix "$PWD/out/install"
```

A consumer in the same repo (a packaging test, for example) then configures with
`-DCMAKE_PREFIX_PATH="$PWD/out/install"`. `cmake --install <dir>` with no `--prefix`, and the
`install` build target, write to `CMAKE_INSTALL_PREFIX`, whose default is a system directory: the user
runs those, if at all.

## Sources

- CMake 4.5.1 documentation, https://cmake.org/cmake/help/latest/ : `cmake_minimum_required`,
  `project`, `add_library`, `target_sources`, `target_include_directories`, `target_link_libraries`,
  `target_compile_features`, `target_precompile_headers`, `install`, `include_directories`,
  `link_libraries`, `add_definitions`; manuals `cmake(1)`, `ctest(1)`, `cmake-buildsystem(7)`,
  `cmake-compile-features(7)`, `cmake-generator-expressions(7)`; properties `CXX_STANDARD`,
  `CXX_EXTENSIONS`; variables `CMAKE_BUILD_TYPE`, `CMAKE_MSVC_RUNTIME_LIBRARY`,
  `CMAKE_MSVC_RUNTIME_CHECKS`; policies CMP0028, CMP0076, CMP0092, CMP0117, CMP0128, CMP0141, CMP0184;
  modules `GNUInstallDirs`, `CMakePackageConfigHelpers`; release notes for 4.5.
- CMake 4.5.1 source, `Modules/Compiler/GNU.cmake`, `Modules/Compiler/Clang.cmake`,
  `Modules/Platform/Windows-MSVC.cmake`, `Modules/CMakeCXXInformation.cmake` (default flags).
