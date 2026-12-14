# CMakePresets.json

A presets file records how the project is configured, built and tested, so that every developer and
every CI job runs the same thing with one short command. Checked against `cmake-presets(7)` of
CMake 4.5.1. The JSON below was validated against the JSON schema published with that manual; it was
not run through CMake (see the note at the top of `SKILL.md`).

## The two files

| File | Purpose | Version control |
|---|---|---|
| `CMakePresets.json` | the project's presets, shared by everyone | committed |
| `CMakeUserPresets.json` | one developer's own presets (local compiler, local paths) | never committed; add it to the ignore file |

Both live next to the top-level `CMakeLists.txt` and have the same format. `CMakeUserPresets.json`
includes `CMakePresets.json` implicitly, so a user preset can inherit from a project preset; the reverse
is not allowed. Conan's `CMakeToolchain` generator writes a `CMakeUserPresets.json` of its own when the
recipe declares a layout, one more reason not to commit that file.

## Schema versions

The `"version"` field selects the schema. Each version needs the CMake release that introduced it, so
choose the lowest version that has what you need.

| `version` | CMake | Added |
|---|---|---|
| 1 | 3.19 | configure presets, macro expansion |
| 2 | 3.20 | build presets, test presets |
| 3 | 3.21 | `condition`; `installDir`, `toolchainFile`; `binaryDir` and `generator` optional; `${hostSystemName}` |
| 4 | 3.23 | `include` (other preset files); `${fileDir}`; build preset `resolvePackageReferences` |
| 5 | 3.24 | `${pathListSep}`; test output `testOutputTruncation` |
| 6 | 3.25 | package presets, workflow presets; test output `outputJUnitFile` |
| 7 | 3.27 | configure preset `trace`; `$penv{}` in `include` |
| 8 | 3.28 | `$schema` field |
| 9 | 3.30 | more macro expansion in `include` |
| 10 | 3.31 | `$comment` anywhere; configure preset `graphviz` |
| 11 | 4.3 | test preset `jobs` accepts an empty string |
| 12 | 4.4 | `warnings.dev` and `errors.dev` renamed to `author`; `uninitialized`, `unusedCli` and `installAbsoluteDestination` in `warnings` and `errors`; `${fileDir}` always refers to the file that contains it; test preset `testPassthroughArguments` |
| 13 | 4.5 | `warnings.strict`, `warnings.nonTargetDirective` and the matching `errors`; `${configurePresetName}` |

The `$comment` key for documentation exists only from version 10. In older versions use `description`.

## The preset kinds

| Kind | Array | Run with | Since |
|---|---|---|---|
| configure | `configurePresets` | `cmake --preset <name>` | version 1 |
| build | `buildPresets` | `cmake --build --preset <name>` | version 2 |
| test | `testPresets` | `ctest --preset <name>` | version 2 |
| package | `packagePresets` | `cpack --preset <name>` | version 6 |
| workflow | `workflowPresets` | `cmake --workflow --preset <name>` | version 6 |

- A **configure preset** chooses the generator, the build directory (`binaryDir`), the install prefix
  (`installDir`), the toolchain file, cache variables and environment variables.
- A **build preset** and a **test preset** name their `configurePreset` and take the build directory
  from it. A build preset can set `configuration` (the `--config` value for multi-configuration
  generators), `targets` and `jobs`. A test preset can set `configuration`, `output` and `execution`
  options and environment variables.
- A **workflow preset** is a list of steps. The first step must be a configure preset; every later
  step must be a build, test or package preset whose `configurePreset` is that one.
- Names must be unique within a kind; a build preset may have the same name as its configure preset,
  which keeps the commands symmetrical.
- `cmake --list-presets` lists configure presets; `cmake --list-presets=all` lists every kind.

## Inheritance and conditions

- `"inherits"` takes one name or a list. Every field is inherited except `name`, `hidden`,
  `inherits`, `description` and `displayName`. When two parents set the same field, the one listed
  first wins.
- `cacheVariables` and `environment` are merged key by key across the chain. Setting a key to `null`
  removes an inherited value.
- `"hidden": true` makes a preset a base only: it cannot be used on the command line and need not be
  complete.
- `"condition"` (version 3+) enables or disables a preset, typically by host system.

## Macros

| Macro | Expands to |
|---|---|
| `${sourceDir}` | the project source directory |
| `${sourceParentDir}`, `${sourceDirName}` | its parent directory; its last path component |
| `${presetName}` | the name of the preset being used, also when the field was inherited |
| `${generator}` | the generator of the configure preset |
| `${hostSystemName}` | the value of `CMAKE_HOST_SYSTEM_NAME` (version 3+) |
| `${fileDir}` | the directory of the presets file (version 4+) |
| `${pathListSep}` | `:` or `;` (version 5+) |
| `${dollar}` | a literal `$` |
| `$env{NAME}` | an environment variable, taking the preset's `environment` field into account |
| `$penv{NAME}` | the same variable from the parent process only; use it to extend `PATH` |

`"binaryDir": "${sourceDir}/build/${presetName}"` in a hidden base preset gives each preset that
inherits it its own build directory, because `${presetName}` is expanded for the preset in use.

## A complete example

Schema version 6 (CMake 3.25 or later). Ninja, one build directory per preset under `build/`, install
prefix inside the repo, warnings as errors, and two sanitizer configurations for GCC or Clang.

```json
{
  "version": 6,
  "cmakeMinimumRequired": { "major": 3, "minor": 25, "patch": 0 },
  "configurePresets": [
    {
      "name": "base",
      "hidden": true,
      "generator": "Ninja",
      "binaryDir": "${sourceDir}/build/${presetName}",
      "installDir": "${sourceDir}/out/install/${presetName}",
      "cacheVariables": {
        "CMAKE_EXPORT_COMPILE_COMMANDS": "ON",
        "CMAKE_COMPILE_WARNING_AS_ERROR": "ON"
      }
    },
    {
      "name": "dev",
      "displayName": "Debug",
      "description": "Daily development: no optimisation, debug information, warnings as errors",
      "inherits": "base",
      "cacheVariables": {
        "CMAKE_BUILD_TYPE": "Debug"
      }
    },
    {
      "name": "release",
      "displayName": "Release",
      "description": "Optimised build, NDEBUG defined",
      "inherits": "base",
      "cacheVariables": {
        "CMAKE_BUILD_TYPE": "Release"
      }
    },
    {
      "name": "sanitizer-base",
      "hidden": true,
      "inherits": "base",
      "description": "GCC and Clang only; MSVC has a different option syntax",
      "condition": {
        "type": "notEquals",
        "lhs": "${hostSystemName}",
        "rhs": "Windows"
      },
      "cacheVariables": {
        "CMAKE_BUILD_TYPE": "RelWithDebInfo"
      }
    },
    {
      "name": "asan",
      "displayName": "AddressSanitizer + UndefinedBehaviorSanitizer",
      "inherits": "sanitizer-base",
      "cacheVariables": {
        "CMAKE_CXX_FLAGS": "-fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer"
      }
    },
    {
      "name": "tsan",
      "displayName": "ThreadSanitizer",
      "inherits": "sanitizer-base",
      "cacheVariables": {
        "CMAKE_CXX_FLAGS": "-fsanitize=thread -fno-omit-frame-pointer"
      }
    }
  ],
  "buildPresets": [
    { "name": "dev", "configurePreset": "dev" },
    { "name": "release", "configurePreset": "release" },
    { "name": "asan", "configurePreset": "asan" },
    { "name": "tsan", "configurePreset": "tsan" }
  ],
  "testPresets": [
    {
      "name": "test-base",
      "hidden": true,
      "output": { "outputOnFailure": true },
      "execution": { "noTestsAction": "error" }
    },
    { "name": "dev", "inherits": "test-base", "configurePreset": "dev" },
    { "name": "release", "inherits": "test-base", "configurePreset": "release" },
    {
      "name": "asan",
      "inherits": "test-base",
      "configurePreset": "asan",
      "environment": {
        "UBSAN_OPTIONS": "print_stacktrace=1"
      }
    },
    {
      "name": "tsan",
      "inherits": "test-base",
      "configurePreset": "tsan",
      "environment": {
        "TSAN_OPTIONS": "halt_on_error=1"
      }
    }
  ],
  "workflowPresets": [
    {
      "name": "dev",
      "steps": [
        { "type": "configure", "name": "dev" },
        { "type": "build", "name": "dev" },
        { "type": "test", "name": "dev" }
      ]
    },
    {
      "name": "asan",
      "steps": [
        { "type": "configure", "name": "asan" },
        { "type": "build", "name": "asan" },
        { "type": "test", "name": "asan" }
      ]
    },
    {
      "name": "tsan",
      "steps": [
        { "type": "configure", "name": "tsan" },
        { "type": "build", "name": "tsan" },
        { "type": "test", "name": "tsan" }
      ]
    },
    {
      "name": "release",
      "steps": [
        { "type": "configure", "name": "release" },
        { "type": "build", "name": "release" },
        { "type": "test", "name": "release" }
      ]
    }
  ]
}
```

How to use it:

```bash
cmake --list-presets                 # the configure presets that are enabled on this host
cmake --workflow --preset dev        # configure, build, test
cmake --preset asan && cmake --build --preset asan && ctest --preset asan
cmake --install build/release --prefix "$PWD/out/install/release"
```

Why it is written this way:

- **`base` is hidden** and holds what every configuration shares. `CMAKE_EXPORT_COMPILE_COMMANDS`
  gives clang-tidy its database; `CMAKE_COMPILE_WARNING_AS_ERROR` (CMake 3.24+) makes warnings fail
  the build without the project hard-coding `-Werror`.
- **The language standard is not in the presets.** It belongs to the project (`CMakeLists.txt`), so
  that a build without presets gets the same standard.
- **Sanitizer flags go into `CMAKE_CXX_FLAGS`.** CMake passes that variable to every compiler
  invocation, including the ones that drive linking, so the sanitizer run-time is linked as well. A
  project with C sources sets `CMAKE_C_FLAGS` to the same value. Setting the variable in a preset
  replaces what the `CXXFLAGS` environment variable would have provided.
- **`RelWithDebInfo` for the sanitizer presets**: optimised, with debug information for readable
  reports. `NDEBUG` is defined in that configuration, so `assert` is off; use `Debug` instead if the
  tests rely on assertions.
- **`-fno-sanitize-recover=all`** makes an UndefinedBehaviorSanitizer finding end the program with a
  failure. Without it the finding is printed and the test still passes.
- **`TSAN_OPTIONS=halt_on_error=1`** stops at the first data race; by default ThreadSanitizer
  continues after a report (its exit status when it found something is 66 by default).
- **The condition** keeps the GCC/Clang flag syntax away from a Windows host. An MSVC
  AddressSanitizer build uses `/fsanitize=address` and has its own constraints
  (`warnings-hardening-sanitizers.md`).
- **`noTestsAction: error`** is `--no-tests=error`: a run that finds no tests fails instead of
  passing.
- **`installDir` is inside the repo**, so the configured install prefix is too. Pass `--prefix` to
  `cmake --install` anyway: the command then stays safe whatever the preset says.
- **No compiler is named.** Which compiler to use is a property of the machine or the CI job: set it
  with the `CXX` environment variable, a toolchain file, or a user preset.

A package manager adds one field to `base`: for vcpkg,
`"toolchainFile": "$env{VCPKG_ROOT}/scripts/buildsystems/vcpkg.cmake"` (`dependencies.md`).

## A user preset

`CMakeUserPresets.json`, not committed, for one developer's choices:

```json
{
  "version": 6,
  "configurePresets": [
    {
      "name": "dev-clang",
      "inherits": "dev",
      "cacheVariables": {
        "CMAKE_CXX_COMPILER": "clang++",
        "CMAKE_CXX_COMPILER_LAUNCHER": "ccache"
      }
    }
  ]
}
```

The compiler is fixed on the first configure of a build directory. Because a new preset name means a
new `binaryDir` here, that is not a problem; to change the compiler of an existing build directory,
configure with `--fresh` (3.24+).

## Rules for presets

- One `binaryDir` per preset. Two presets sharing a directory overwrite each other's cache.
- No secrets, tokens or absolute paths of one machine in `CMakePresets.json`. Paths come from
  `${sourceDir}` or from an environment variable through `$env{...}`.
- Keep project logic out of presets. A preset selects options; the `CMakeLists.txt` must still
  configure correctly with none.
- Do not put warning flags in presets if they are part of the project's quality bar: they would not
  apply to a build without presets. Put them on the targets
  (`warnings-hardening-sanitizers.md`).
- When raising `"version"`, raise `cmakeMinimumRequired` and the project's
  `cmake_minimum_required` with it.
- CI uses the same presets as developers. A CI-only setting is a preset that inherits the shared one.

## Sources

- CMake 4.5.1, `cmake-presets(7)` and its JSON schema,
  https://cmake.org/cmake/help/latest/manual/cmake-presets.7.html ; `cmake(1)` (`--preset`,
  `--list-presets`, `--workflow`, `--fresh`, `--install --prefix`); `ctest(1)`; variables
  `CMAKE_<LANG>_FLAGS`, `CMAKE_COMPILE_WARNING_AS_ERROR`, `CMAKE_EXPORT_COMPILE_COMMANDS`.
- Clang 23.1 documentation: UndefinedBehaviorSanitizer, ThreadSanitizer (run-time flags).
- GCC 16.2 manual, "Program Instrumentation Options" (`-fsanitize-recover`).
- Conan 2 documentation, `CMakeToolchain` (the generated `CMakeUserPresets.json`).
