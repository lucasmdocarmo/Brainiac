# Dependencies

How a CMake project gets the libraries it uses: `find_package`, `FetchContent`, vcpkg in manifest
mode, Conan 2. Checked against the CMake 4.5.1, vcpkg (Microsoft Learn) and Conan 2.34 documentation,
and re-checked on 2026-11-30 (Conan 2.35.0 was released that day; the statements below hold for it).
The snippets were not executed (see the note at the top of `SKILL.md`); the JSON was parsed for
syntax.

Three rules hold whatever the tool:

1. **The project's CMake files only say what they need**, with `find_package` and
   `target_link_libraries`. Where the package comes from (a system package, vcpkg, Conan) is decided
   outside the `CMakeLists.txt`, by a toolchain file or a prefix path. That keeps the project buildable
   by a distribution packager who uses none of your tools.
2. **Every dependency is pinned** to an exact version that is recorded in the repo.
3. **A dependency's build runs code on the build machine.** Adding one is a decision for the user:
   licence, maintenance and known vulnerabilities are checked first
   (`.claude/rules/cpp/security.md`).

## Choosing

| | `find_package` only | `FetchContent` | vcpkg manifest mode | Conan 2 |
|---|---|---|---|---|
| What it does | uses a package already on the machine | downloads source at configure time and builds it inside your build | builds or restores packages, then `find_package` finds them | builds or downloads packages, generates files that `find_package` finds |
| Extra tool to install | none | none (a download tool such as Git for `GIT_REPOSITORY`) | vcpkg | Conan (Python) |
| Pinning | none by itself: whatever version is installed | commit hash or `URL_HASH` in the CMake file | `builtin-baseline` and `overrides` in `vcpkg.json` | versions in the `conanfile`, plus `conan.lock` |
| Dependency is built with | whatever built the installed package | your compiler and flags, as part of your build | the triplet's settings, once per configuration, then cached | the profile's settings; prebuilt binaries when one matches |
| Rebuild cost | none | rebuilt in every fresh build directory | cached in the binary cache | cached in the Conan cache |
| Transitive dependencies | the package's config file must find them | each must be declared; name clashes are yours to solve | resolved by vcpkg | resolved by Conan |
| Fits | system libraries; packaging by a distribution | a few small CMake-based libraries, test frameworks | many dependencies, Windows included, one registry of ports | many dependencies, several configurations, own package repository |

Do not mix two package managers in one project, and do not replace the one a repo already uses: that
is a task of its own, agreed with the user.

## `find_package`

```cmake
find_package(fmt 11 CONFIG REQUIRED)    # 11 or newer, as far as fmt's version file accepts it
find_package(Threads REQUIRED)

target_link_libraries(geometry
  PUBLIC  fmt::fmt
  PRIVATE Threads::Threads
)
```

**Two search modes.**

- **Config mode** looks for a file written by the package itself: `<Name>Config.cmake` or
  `<lowercase-name>-config.cmake` (and, in current CMake, a `.cps` file). It defines imported targets
  with the package's real usage requirements. A `<Name>ConfigVersion.cmake` next to it decides whether
  the requested version is acceptable.
- **Module mode** looks for `Find<Name>.cmake` in `CMAKE_MODULE_PATH` and then among the find modules
  shipped with CMake. A find module is written by someone other than the package's authors and works
  by searching for headers and libraries, so it can be wrong or out of date.

The basic signature tries Module mode first, then Config mode. `CMAKE_FIND_PACKAGE_PREFER_CONFIG`
(3.15+) reverses the order; the keyword `CONFIG` forces Config mode and `MODULE` forces Module mode.
Write `CONFIG` when you know the package ships a config file: a stale find module then cannot shadow
it.

**Where it looks.** Config mode searches the prefixes in `<Name>_ROOT` (variable and environment
variable), `CMAKE_PREFIX_PATH`, and the system's standard locations. Point CMake at a non-standard
prefix from outside the project:

```bash
cmake -S . -B build -DCMAKE_PREFIX_PATH="$PWD/out/install"
```

Do not hard-code a prefix in `CMakeLists.txt`.

**Use the imported targets.** A package that defines `fmt::fmt` carries its include directories,
definitions and transitive libraries in the target. The older style, variables such as
`<Name>_INCLUDE_DIRS` and `<Name>_LIBRARIES`, loses the scope information and the transitive
requirements; use it only for a find module that offers nothing else. The exact target names come from
the package's documentation, or the find module's page in the CMake manual.

- `REQUIRED` stops the configure step with an error when the package is missing. Without it, check
  `<Name>_FOUND` yourself.
- Imported targets are treated as system targets by default (property `SYSTEM`, 3.25+ to change it):
  their include directories are passed as system include directories, so warnings from their headers do
  not appear in your build.
- `Threads::Threads` (module `FindThreads`) is the portable way to link the thread library. Set
  `THREADS_PREFER_PTHREAD_FLAG` to `TRUE` before `find_package(Threads)` to get the `-pthread` flag
  where the compiler supports it.

## `FetchContent`

`FetchContent` (3.11+; `FetchContent_MakeAvailable` 3.14+) downloads a dependency during the configure
step and, for a CMake project, adds it with `add_subdirectory`, so its targets are built as part of
your build.

```cmake
include(FetchContent)

FetchContent_Declare(
  Catch2
  GIT_REPOSITORY https://github.com/catchorg/Catch2.git
  GIT_TAG        <full 40-character commit hash>   # the release it corresponds to, as a comment
  SYSTEM                                           # 3.25+: its headers are system headers for consumers
  EXCLUDE_FROM_ALL                                 # 3.28+: built only when something depends on it
  FIND_PACKAGE_ARGS 3                              # 3.24+: try find_package(Catch2 3) first
)

FetchContent_Declare(
  some_archive
  URL      https://example.com/some_archive-1.4.2.tar.gz
  URL_HASH SHA256=<64 hex digits>
)

FetchContent_MakeAvailable(Catch2 some_archive)

target_link_libraries(geometry_tests PRIVATE Catch2::Catch2WithMain)
```

The two `<...>` values are placeholders: put the real hash there.

**Pinning.**

- `GIT_TAG` accepts a branch, a tag or a commit hash. A branch moves, and a tag can be moved by
  whoever controls the repository. CMake's documentation advises a commit hash when you do not control
  the server: it identifies the content. Write the full hash and put the human-readable version in a
  comment.
- For an archive, always give `URL_HASH`: the download is then verified, and a changed archive is an
  error and not a silent change of your build.

**Options.**

| Option | CMake | Effect |
|---|---|---|
| `FIND_PACKAGE_ARGS [args...]` | 3.24 | `FetchContent_MakeAvailable` first calls `find_package(<name> args...)` and downloads only when that fails. Lets a packager supply the dependency. Do not put `REQUIRED` in the arguments: the fallback would never run. |
| `OVERRIDE_FIND_PACKAGE` | 3.24 | later `find_package(<name>)` calls are satisfied by the fetched content. Cannot be combined with `FIND_PACKAGE_ARGS`. |
| `SYSTEM` | 3.25 | sets the `SYSTEM` directory property on the added subdirectory, so the dependency's targets expose their include directories as system include directories. This is what keeps its header warnings out of your `-Werror` build. |
| `EXCLUDE_FROM_ALL` | 3.28 | the dependency's targets are not part of the default build unless something you build depends on them. |
| `SOURCE_SUBDIR <dir>` | | use a `CMakeLists.txt` in a subdirectory of the content, or point at a directory without one to download without adding it to the build |

**Cache variables** (set by whoever builds, not by the project):

| Variable | Effect |
|---|---|
| `FETCHCONTENT_BASE_DIR` | where content is downloaded and built; default `${CMAKE_BINARY_DIR}/_deps`. Keep it short on Windows (path-length limits). |
| `FETCHCONTENT_SOURCE_DIR_<UPPERCASE_NAME>` | use an existing source directory for one dependency; nothing is downloaded. The supported way to work on a dependency locally. |
| `FETCHCONTENT_FULLY_DISCONNECTED` | no download or update at all. Only valid when the content is already there; the documentation says it is not a way to block network access on a first run. |
| `FETCHCONTENT_UPDATES_DISCONNECTED` | skip the update step's network access for Git and Mercurial; a first download still happens |
| `FETCHCONTENT_TRY_FIND_PACKAGE_MODE` | `OPT_IN` (default: only with `FIND_PACKAGE_ARGS`), `ALWAYS`, `NEVER` (3.24+) |

**What to watch.**

- The first `FetchContent_Declare` for a name wins; later declarations of the same name are ignored.
  In a tree of projects, the top-level project therefore decides the version. Declare everything
  before the first `FetchContent_MakeAvailable`.
- The dependency is configured inside your build. Its targets share one global namespace with yours,
  and its `option()` and cache variables share yours. Set the options you need before
  `FetchContent_MakeAvailable`, for example a variable that turns the dependency's own tests off.
- Directory-scope settings of your project made before the call (`add_compile_options`,
  `CMAKE_CXX_FLAGS`, `CMAKE_CXX_STANDARD`) apply to the dependency's targets too. This is one more
  reason to keep warning flags on your own targets.
- Because the download location is inside the build directory by default, a fresh build directory
  downloads and builds everything again. For large dependencies use a package manager.
- `ExternalProject_Add` is different: it downloads and builds at **build** time as a separate
  project, so its targets are not visible to your `CMakeLists.txt`.

## vcpkg: manifest mode

In manifest mode a `vcpkg.json` in the repo root lists the dependencies. The vcpkg toolchain file
detects it and runs `vcpkg install` during the configure step; packages are installed under the
build directory (default `${CMAKE_BINARY_DIR}/vcpkg_installed`), not into a machine-wide location.

```json
{
  "$schema": "https://raw.githubusercontent.com/microsoft/vcpkg-tool/main/docs/vcpkg.schema.json",
  "name": "geometry",
  "version": "1.2.0",
  "builtin-baseline": "<40-character commit id of the vcpkg repository>",
  "dependencies": [
    "fmt",
    {
      "name": "boost-program-options",
      "version>=": "1.84.0"
    },
    {
      "name": "curl",
      "default-features": false,
      "features": ["ssl"]
    }
  ],
  "overrides": [
    { "name": "fmt", "version": "11.0.2" }
  ],
  "features": {
    "tests": {
      "description": "Build the test suite",
      "dependencies": ["catch2"]
    }
  }
}
```

The version numbers above are examples of the syntax, not recommendations; take real ones from the
registry.

- **`builtin-baseline`** is a commit of the vcpkg repository. It fixes the version of every port that
  has no stricter constraint, and the `vcpkg.json` reference makes it required for a top-level
  manifest that uses versioning (`version>=`, `overrides`) without a `default-registry`. It is what
  makes the build reproducible: without a baseline the manifest records no port versions at all.
  `vcpkg x-update-baseline --add-initial-baseline` writes the
  first one and `vcpkg x-update-baseline` moves it forward; the command is marked experimental in the
  vcpkg documentation.
- **`"version>="`** is a minimum. **`overrides`** pins a port to an exact version and is honoured only
  in the top-level manifest.
- **Features of a dependency**: `"features"` on a dependency object adds optional parts of that port;
  `"default-features": false` drops the port's defaults.
- **Features of your project**: the top-level `"features"` map declares optional dependency groups.
  They are selected with the CMake variable `VCPKG_MANIFEST_FEATURES`, which must be set before the
  first `project()` call (the toolchain file runs there), normally in a preset.
- `vcpkg new --application` creates a manifest; `vcpkg add port <name>` adds a dependency to it.

**The toolchain file.** vcpkg hooks into CMake through `CMAKE_TOOLCHAIN_FILE`. Put it in the presets,
with the vcpkg location taken from an environment variable:

```json
{
  "version": 3,
  "configurePresets": [
    {
      "name": "dev",
      "generator": "Ninja",
      "binaryDir": "${sourceDir}/build/${presetName}",
      "toolchainFile": "$env{VCPKG_ROOT}/scripts/buildsystems/vcpkg.cmake",
      "cacheVariables": {
        "CMAKE_BUILD_TYPE": "Debug"
      }
    }
  ]
}
```

- The toolchain file is read during the first `project()` call. It cannot be added to an existing
  build directory: configure a new one or use `cmake --fresh`.
- After that, the project uses plain `find_package(fmt CONFIG REQUIRED)` and imported targets. vcpkg
  prints the `find_package` and `target_link_libraries` lines for each port when it installs it.
- The target platform and linkage are chosen by the **triplet** (`VCPKG_TARGET_TRIPLET`, for example
  `x64-windows` or `x64-linux`); vcpkg detects a default for the host.
- To use your own toolchain file as well, set the CMake cache variable
  `VCPKG_CHAINLOAD_TOOLCHAIN_FILE` to it. That affects your project only: vcpkg builds ports with the
  triplet's settings, so for the ports to use the same toolchain a custom triplet sets the triplet
  variable of the same name ("vcpkg in CMake projects", "Triplet variables").

**Binary caching.** After building a port, vcpkg stores the result as a binary package and restores
it the next time the same package is needed with the same inputs (vcpkg hashes the relevant files and
the compiler and tool versions). It is on by default with a local folder: the first of
`VCPKG_DEFAULT_BINARY_CACHE`, `%LOCALAPPDATA%\vcpkg\archives` or `%APPDATA%\vcpkg\archives` on Windows,
and `$VCPKG_DEFAULT_BINARY_CACHE`, `$XDG_CACHE_HOME/vcpkg/archives` or `$HOME/.cache/vcpkg/archives`
elsewhere. Other locations, including remote stores for CI, are configured with the environment
variable `VCPKG_BINARY_SOURCES` or the `--binarysource` option. That cache is shared by every project
on the machine: never delete or empty it as part of a build.

**Overlay ports** in one line: a directory of port definitions given with `--overlay-ports=<dir>`,
the `overlay-ports` array of `vcpkg-configuration.json` or the `VCPKG_OVERLAY_PORTS` variable takes
priority over the registry, which is how a project patches a port or adds one the registry lacks.

`vcpkg integrate install` changes build integration for the whole user account; the kit leaves that
to the user.

## Conan 2

Conan resolves a dependency graph from a `conanfile`, downloads or builds each package for the
settings in a **profile**, keeps them in its cache (the Conan home, `~/.conan2` unless `CONAN_HOME`
says otherwise), and generates files that let CMake find them.

`conanfile.txt`, enough for consuming packages:

```ini
[requires]
fmt/11.0.2
zlib/1.3.1

[test_requires]
catch2/3.7.1

[generators]
CMakeDeps
CMakeToolchain

[options]
fmt/*:shared=False

[layout]
cmake_layout
```

`conanfile.py`, needed as soon as there is logic (a dependency only on one platform, options that
depend on settings) or the project is itself packaged:

```python
from conan import ConanFile
from conan.tools.cmake import cmake_layout


class GeometryRecipe(ConanFile):
    settings = "os", "compiler", "build_type", "arch"
    generators = "CMakeDeps", "CMakeToolchain"

    def requirements(self):
        self.requires("fmt/11.0.2")
        self.requires("zlib/1.3.1")

    def build_requirements(self):
        self.test_requires("catch2/3.7.1")

    def layout(self):
        cmake_layout(self)
```

The versions are examples of the syntax; take real ones from the package index you use.

The commands (the user runs the ones that change the Conan home):

```bash
conan profile detect                       # once per machine: writes the default profile into the Conan home
conan install . --build=missing            # resolve, download or build, generate the CMake files
conan install . --build=missing -s build_type=Debug
conan lock create .                        # write conan.lock with the exact versions and revisions
conan install . --build=missing --lockfile=conan.lock
```

- **Profile.** `conan profile detect` guesses the compiler, its version, the C++ standard
  (`compiler.cppstd`), the standard library and the architecture, and sets `build_type=Release`. It is
  a starting point: a team that needs identical binaries keeps its profiles in the repo and passes
  them with `-pr <file>`. Settings can be overridden per command with `-s name=value`.
- **`--build=missing`** builds from source any package whose binary is not found. The default is to
  fail with a "missing binary" error.
- **Generators.** `CMakeDeps` writes a config file per dependency, so
  `find_package(fmt REQUIRED)` and `fmt::fmt` work unchanged. `CMakeToolchain` writes
  `conan_toolchain.cmake`, which passes the profile's settings to CMake, and a presets file.
- **Using them.** With the `cmake_layout`, the generated files go to `build/<build_type>/generators`
  on a single-configuration generator (`build/generators` on a multi-configuration one), and Conan
  writes a `CMakeUserPresets.json` next to the `CMakeLists.txt` that includes its generated presets
  (the Conan documentation uses one named `conan-release`), so `cmake --preset conan-release`
  configures with the toolchain file. That generated file uses presets schema 4 (CMake 3.23+). If the repo already has a `CMakeUserPresets.json` that Conan did not write, Conan leaves it
  alone. Without presets, pass `-DCMAKE_TOOLCHAIN_FILE=<generators-dir>/conan_toolchain.cmake` on the
  first configure.
- **Options in Conan 2** are written `<package>/<version-pattern>:<option>=<value>`:
  `fmt/*:shared=True` in a profile or a `conanfile.txt`, `-o "fmt/*:shared=True"` on the command
  line, `*:shared=True` for every package that has the option. The Conan documentation recommends setting dependency options in
  profiles; values in `conanfile.txt` come without strong guarantees.
- **Version ranges** (`fmt/[>=11 <12]`) are allowed, and a recipe revision can be pinned with
  `#<revision>`. With ranges, the lockfile is what makes two installs give the same result.
- **Lockfiles.** `conan lock create .` writes `conan.lock` next to the conanfile with every resolved
  version and revision. A `conan.lock` found there is used automatically by later commands; in CI
  pass `--lockfile=conan.lock` explicitly so its absence is an error. Commit it. Create it again when
  a requirement changes. A lockfile made for one configuration may lack packages that only another
  configuration needs: create it for each, or use `--lockfile-partial` knowingly.
- **Never as a build step:** `conan remove`, `conan cache clean` and `conan upload`. The first two
  act on the cache every project shares; the last publishes.

## Keeping dependency warnings out of your build

Your warning flags apply to your translation units, and a translation unit includes the dependency's
headers. What keeps their warnings out is that the compiler treats those headers as system headers:

| How the dependency arrives | What makes its headers system headers |
|---|---|
| `find_package` with imported targets (also through vcpkg and Conan) | imported targets are system targets by default |
| `FetchContent` | the `SYSTEM` keyword of `FetchContent_Declare` (3.25+) |
| `add_subdirectory(third_party/lib)` | `add_subdirectory(... SYSTEM)` (3.25+) |
| a plain include directory | `target_include_directories(t SYSTEM PRIVATE dir)` |

With MSVC, the Ninja and NMake Makefiles generators pass system include directories with
`-external:I` and add `-external:W0` (CMake 3.22+, and a compiler from Visual Studio 2019 version
16.10 or later, where these options stopped being experimental). MSVC by itself applies no different
warning level to external headers unless an `/external:Wn` option is given.

Warnings that come from **compiling the dependency's own sources** (FetchContent builds them in your
tree) are a different matter: they depend on the flags those targets get. Keep your warning flags on
your own targets (`warnings-hardening-sanitizers.md`) and they never reach them.

## Sources

- CMake 4.5.1: `find_package`, `FetchContent`, `FindThreads`, `CMAKE_FIND_PACKAGE_PREFER_CONFIG`,
  target property `SYSTEM`, `target_include_directories`; https://cmake.org/cmake/help/latest/
- vcpkg documentation on Microsoft Learn: "Manifest mode", "vcpkg.json reference", "vcpkg in CMake
  projects", "Binary caching" (concept and reference), "Overlay ports", "Versioning concepts",
  commands `new`, `add`, `x-update-baseline`; https://learn.microsoft.com/vcpkg/
- Conan 2.34 documentation: "Build a simple CMake project using Conan", "Understanding the
  flexibility of using conanfile.py vs conanfile.txt", "conanfile.txt" reference, `conan install`,
  `conan lock create`, `conan profile`, "Lockfiles" tutorial, `CMakeDeps`, `CMakeToolchain`,
  `cmake_layout`, environment variables; https://docs.conan.io/2/
- Microsoft C++ documentation, `/external` (External headers diagnostics).
