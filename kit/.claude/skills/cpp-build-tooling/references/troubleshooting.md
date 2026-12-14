# Troubleshooting configure, compile and link errors

Symptom, cause, fix. Checked against the CMake 4.5.1 documentation and source, the GNU ld manual, the
GCC and libstdc++ manuals and the Microsoft C++ documentation. Commands were not executed (see the
note at the top of `SKILL.md`).

Before anything else: read the **first** error, not the last. Later errors are usually consequences.
For a build error, look at the real command line: `cmake --build <dir> --verbose`, or the entry in
`compile_commands.json`.

## Configure errors (CMake)

| Symptom | Cause | Fix |
|---|---|---|
| CMake 4 stops at `cmake_minimum_required`, saying compatibility with CMake older than 3.5 has been removed | the project (or a dependency) sets a policy version below 3.5; CMake 4.0 turned that into an error | raise the line to `cmake_minimum_required(VERSION <min>...<max>)` with a current range. For third-party code you cannot edit, the person building can set `-DCMAKE_POLICY_VERSION_MINIMUM=3.5`; the CMake documentation says projects should not set that variable for their own code |
| a deprecation warning about compatibility with CMake older than 3.10 | policy version below 3.10, deprecated since CMake 3.31 | same: raise the range |
| no C++ compiler found, or the wrong one is used | no compiler on `PATH`; on Windows, the shell is not a developer command prompt, so `cl` and its environment are missing; or `CXX` points somewhere unexpected | check what the first configure printed as the compiler; set the compiler with the `CXX` environment variable, a toolchain file or `-DCMAKE_CXX_COMPILER=...` on the **first** configure of a build directory |
| changing the compiler, the generator or the toolchain file of an existing build directory has no effect or gives an error | these are fixed when a build directory is first configured and stored in `CMakeCache.txt` | use a new build directory, or `cmake --fresh ...` (3.24+), which removes `CMakeCache.txt` and `CMakeFiles/` first |
| an option keeps its old value after editing `option()` or `set(... CACHE ...)` in `CMakeLists.txt` | a cache entry that exists is not overwritten by its default | pass `-D<name>=<value>` to change it, or configure fresh. `cmake -L <build-dir>` lists the cache entries |
| `Could not find a package configuration file provided by "X"` | Config mode found no `XConfig.cmake` or `x-config.cmake`: the package is not installed, is in a prefix CMake does not search, or the toolchain file of the package manager was not used | add the prefix to `CMAKE_PREFIX_PATH` (from the command line or a preset); check that the vcpkg or Conan toolchain file was given on the first configure; `cmake --debug-find-pkg=X` prints where CMake looked |
| a message starting `By not providing "FindX.cmake" in CMAKE_MODULE_PATH` | the basic `find_package(X)` found neither a find module nor a config file | same as above |
| the package is found but the requested version is rejected | the package's version file does not consider the installed version compatible with the requested one | check the installed version and the compatibility rule the package declares |
| `target_link_libraries` fails: target `Foo::Bar` not found | the name contains `::`, so CMake requires a target; `find_package` was not called, was called after this line, or defines a different target name | call `find_package` first; take the exact target name from the package's documentation |
| the vcpkg or Conan packages are not found although they are installed | the toolchain file is read during the first `project()` call only | configure a new build directory (or `--fresh`) with the toolchain file; never set `CMAKE_TOOLCHAIN_FILE` after `project()` |
| a preset is not listed, or CMake cannot read `CMakePresets.json` | the preset is hidden or its `condition` is false on this host; or the file's `version` is newer than the installed CMake supports; or the JSON is invalid | `cmake --list-presets`; lower the `version` or use a newer CMake (`presets.md` has the table) |
| `compile_commands.json` is missing | the generator is not Ninja or Makefiles, or `CMAKE_EXPORT_COMPILE_COMMANDS` is off | configure with `-G Ninja -DCMAKE_EXPORT_COMPILE_COMMANDS=ON` |
| the build is `Debug` although `CMAKE_BUILD_TYPE=Release` was given, on Visual Studio, Xcode or Ninja Multi-Config | multi-configuration generators ignore `CMAKE_BUILD_TYPE` | `cmake --build <dir> --config Release`, `ctest -C Release` |
| a `$<...>` expression shows up literally in an error or a path | the expression was split at a space or semicolon because it was not quoted, or it is used where generator expressions are not supported | quote the whole expression; check the command's documentation (`cmake-targets.md`) |

Tools for looking inside a configure run: `cmake --trace-expand` (every command executed, with
variables expanded; very verbose), `cmake --debug-find` (the search steps of every `find_*` call),
`cmake --graphviz=<file>` (the target dependency graph), `cmake --system-information` (what CMake
detected about the system and compiler).

## Compile errors

| Symptom | Cause | Fix |
|---|---|---|
| a header is not found | the include directory is not a usage requirement of anything the target links; or the dependency was linked by file name and not as a target; or a `PRIVATE` include directory of a library is needed by its public headers | link the dependency's target; make the library's include directory `PUBLIC` if its public headers need it |
| it compiles on one compiler and fails on another | a compiler extension (`gnu++NN` mode, or MSVC without `/permissive-`); a header included only transitively on one standard library; a feature one compiler lacks | set `CMAKE_CXX_EXTENSIONS OFF` and use `/permissive-`; include what you use; check the feature in `.claude/skills/cpp-standards/SKILL.md` |
| the code uses a newer standard's feature and the compiler rejects it although the standard is set | `CMAKE_CXX_STANDARD` was set after the target was created, so the target did not pick it up; or `CMAKE_CXX_STANDARD_REQUIRED` is off and CMake fell back to an older standard | set the three standard variables before the first target; check the `-std=` flag in `compile_commands.json` |
| a warning in a dependency's header fails the build | the header is not treated as a system header | link the imported target, or use `SYSTEM` (`dependencies.md`, "Keeping dependency warnings out of your build") |
| an unknown warning option is an error on Clang | a GCC-only flag such as `-Wlogical-op` reached Clang together with `-Werror` | guard compiler-specific flags (`warnings-hardening-sanitizers.md`) |
| a file fails only when precompiled headers are disabled, or only outside a unity build | it relies on an include it does not have | add the missing `#include` |
| a file fails only **in** a unity build | name clashes between files that are now one translation unit | rename, or set `SKIP_UNITY_BUILD_INCLUSION` on the file |
| everything recompiles after a small change | a widely included header changed, or a generated header is rewritten on every build | reduce what the header includes; make the generator write the file only when its content changes |

## Link errors

| Symptom | Cause | Fix |
|---|---|---|
| `undefined reference to ...` (GNU ld), `unresolved external symbol` (MSVC LNK2019, followed by LNK1120) | the symbol is declared but no object or library on the link line defines it: a source file is missing from the target, a library is not linked, a function was declared and never defined, or a template or inline function is defined in a `.cpp` file other translation units cannot see | add the source or `target_link_libraries(<target> PRIVATE <dep>)`; define templates and inline functions in the header |
| the same, although the library **is** on the link line, with static libraries on a GNU-style linker | order. ld searches an archive once, at its position on the command line, for symbols that are undefined at that point; an object or archive that comes later and needs it does not cause another search | express the dependency in CMake: `target_link_libraries(A PRIVATE B)` when A uses B. CMake orders the link line from the dependency graph. Hand-written `-l` flags and missing edges between static libraries are the usual cause. Static libraries that need each other can depend on each other in CMake, which then repeats them on the link line |
| the same, for C functions called from C++ | the C header lacks `extern "C"`, so the C++ compiler looks for a mangled name | wrap the declarations in `extern "C"` when compiled as C++ |
| the same, and the missing symbols mention `std::__cxx11` or `[abi:cxx11]` | objects compiled with different values of libstdc++'s `_GLIBCXX_USE_CXX11_ABI` are being linked, typically a prebuilt library from an older GCC | rebuild the library with the current compiler, or, if that is impossible, build your code with the same value of the macro |
| `multiple definition of ...` (GNU ld), `already defined` (MSVC LNK2005, followed by LNK1169) | a non-`inline` function or variable is defined in a header that several translation units include; or the same source file or object is in two libraries that are linked together | mark the header definition `inline` (functions; variables from C++17) or move it to one `.cpp` file; list each source in one target only |
| the program links but behaves strangely, and two translation units define the same class or inline function differently | a one-definition-rule violation: the same name, different definitions, often caused by different compile definitions or options in different targets. The linker is not required to diagnose it | make every definition that affects a type's layout `PUBLIC` on the library that owns the type; build all parts with the same standard-library settings; GCC reports violations it sees during link-time optimisation (`-Wodr`, on by default) |
| MSVC `LNK2038: mismatch detected for 'RuntimeLibrary'` | objects built with different run-time library options (`/MD`, `/MDd`, `/MT`, `/MTd`) are linked together; all modules in one link must use the same one | choose one for the whole build with `CMAKE_MSVC_RUNTIME_LIBRARY` (3.15+), for example `MultiThreaded$<$<CONFIG:Debug>:Debug>DLL` for `/MD` and `/MDd`, and build the dependencies the same way (the vcpkg triplet or the Conan profile decides it for packages). Do not edit `CMAKE_CXX_FLAGS` for this |
| MSVC `LNK2038: mismatch detected for '_ITERATOR_DEBUG_LEVEL'` | objects built with different standard library debugging levels are linked, typically Debug with Release; the level can change the representation of standard library types | link Debug with Debug and Release with Release: use dependencies built for the same configuration |
| MSVC `LNK2038: mismatch detected for '_MSC_VER'` | a library built with a compiler whose major and minor version differ from yours, according to the linker's check | rebuild the library with the current toolset, or use the toolset the library was built with |
| MSVC warning LNK4098, a default library conflicts with use of other libs | incompatible run-time libraries are being mixed | first make the run-time library option consistent, as for the `RuntimeLibrary` mismatch |
| undefined references to `pthread_create` and similar, or a threaded program that fails at run time on a platform that needs `-pthread` | the thread library flag is missing; `-pthread` must be used for compiling and for linking | `find_package(Threads REQUIRED)` and `target_link_libraries(<target> PRIVATE Threads::Threads)`; set `THREADS_PREFER_PTHREAD_FLAG` to `TRUE` before the `find_package` to get the `-pthread` flag |
| a linker error about a relocation that cannot be used when making a shared object, asking to recompile with `-fPIC` | a static library without position-independent code is linked into a shared library | set `POSITION_INDEPENDENT_CODE ON` on the static library, or `CMAKE_POSITION_INDEPENDENT_CODE=ON` for the build |
| undefined references to sanitizer functions (`__asan_...`, `__tsan_...`, `__ubsan_...`) | compiled with `-fsanitize=...` but linked without it | put the option on the link line too; in CMake, `CMAKE_CXX_FLAGS` reaches both (`presets.md`) |
| a shared library's symbols are undefined for its users on Windows, or missing after turning on hidden visibility | the symbols are not exported | mark the interface with the export macro from `generate_export_header` (`warnings-hardening-sanitizers.md`) |
| MSVC `LNK1104: cannot open file` | the file is missing, or it cannot be written because the program is still running or loaded in a debugger | check the path and the configuration (Debug or Release directory); stop the running program |

## ABI mismatches

An ABI mismatch is two parts of a program disagreeing about the layout of a type or the name of a
symbol. When the names differ, the linker reports it (the rows above). When only the layout differs,
nothing reports it and the program misbehaves at run time. Sources of mismatch that the toolchains
document:

- **libstdc++ dual ABI.** `_GLIBCXX_USE_CXX11_ABI` selects between two implementations of
  `std::string`, `std::list` and related types, with different symbol names. The libstdc++ manual
  states that this choice is independent of the `-std` option, so that C++03 and C++11 code can be
  linked together.
- **libstdc++ debug mode.** `_GLIBCXX_DEBUG` changes the size and behaviour of the containers; code
  built with it and code built without it may be linked only if no container instantiation is passed
  between them.
- **MSVC run-time library and iterator debug level.** `/MD` versus `/MT`, and Debug versus Release,
  as above. The linker checks these (`LNK2038`).
- **MSVC toolset versions.** The linker also checks `_MSC_VER`.
- **Different standard libraries.** A program should use one C++ standard library. libstdc++ and
  libc++ are separate implementations of the same types.
- **Different language standards.** Whether objects compiled with different `-std` values can be
  linked is a promise of the specific compiler and library release, not of the language. The kit's
  C++20 reference notes that GCC states its C++20 ABI was not stable before GCC 16
  (`.claude/skills/cpp-standards/references/cpp20.md`). The safe rule is one standard, one compiler version and
  one set of library-affecting definitions for everything that is linked together and exchanges
  standard library types, which is what a package manager with a single profile or triplet gives you.

## When the build directory itself is the problem

Symptoms: errors that make no sense after switching branch, compiler, generator or package versions;
a configure step that keeps finding an old path; a build that fails here and works in a fresh clone.

1. `cmake --fresh --preset <name>` (or `cmake --fresh -S . -B <dir> ...`): removes `CMakeCache.txt`
   and `CMakeFiles/` and configures from scratch. CMake 3.24+.
2. If that is not enough, delete this repo's own build directory and configure again. That is
   always allowed: it holds only generated files.
3. Do **not** reach for the shared caches (the ccache directory, the vcpkg binary cache, the Conan
   home). They are shared by every project and are almost never the cause. If one really is
   suspect, tell the user; emptying it is their decision.

## Sources

- CMake 4.5.1: `cmake(1)` (`--fresh`, `--debug-find`, `--debug-find-pkg`, `--trace-expand`,
  `--graphviz`, `--system-information`, `-L`), `cmake_minimum_required`, `find_package`,
  `target_link_libraries` (including "Cyclic Dependencies of Static Libraries"),
  `CMAKE_POLICY_VERSION_MINIMUM`, `CMAKE_<LANG>_COMPILER`, `CMAKE_MSVC_RUNTIME_LIBRARY`,
  `FindThreads`, `POSITION_INDEPENDENT_CODE`, release notes 4.0; `Source/cmFindPackageCommand.cxx`
  (message texts).
- GNU ld manual, "Command-line Options" (archive search order),
  https://sourceware.org/binutils/docs/ld/Options.html
- GCC 16.2 manual, "Options for Linking" and "Options Controlling the Preprocessor" (`-pthread`).
- libstdc++ manual, "Dual ABI" and "Using the Debug Mode".
- Microsoft C++ documentation: linker errors LNK2019, LNK2005, LNK2038, LNK1104, warning LNK4098,
  `/MD, /MT, /LD`.
