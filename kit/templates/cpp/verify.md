**Verify a C++ change:** configure and build with warnings as errors, then
`ctest --output-on-failure --no-tests=error`, `clang-format --dry-run --Werror` on the files you changed and
`clang-tidy -p <build-dir>`; run memory, lifetime and thread changes under the sanitizers. The exact commands
are in `.claude/brainiac/cpp.md`, "Commands"; this repo's own commands win where it has them.
