# Review of outside C++ skill sources

Ten outside sources and two skill files supplied by the maintainer were read on 2026-11-25 to decide
what braniac-cpp should cover. This file records what each one is, its licence, what was taken from it,
and what was found wrong in it, so the same ground is not reviewed twice.

**How they were used.** As a checklist of topics, never as text. Nothing was copied: several of the
sources have no licence or a restrictive one, and every one of them contained technical errors. Each
topic that went into the kit was written from scratch, checked against primary documentation, and its
examples compiled.

## The sources

| Source | What it is | Licence | Behind the listing |
|---|---|---|---|
| lowleveldevskills.com | A catalogue of 150 skills for systems programming (C and C++, Rust, Zig, bare-metal, kernel, GPU, eBPF) | MIT | github.com/mohitmishra786/low-level-dev-skills |
| mcpmarket: Modern C++ Features | One-file tour of C++11 to C++20 features | Unclear: the market says MIT, the repo's root licence is FSL-1.1-ALv2, the plugin manifest says Apache-2.0 | github.com/thebushidocollective/han |
| mcpmarket: C++ Pro (Modern C++ Expert) | A role prompt plus five reference files (modern C++, templates, concurrency, memory, build tooling) | MIT for code, CC BY 4.0 for text (a vendored copy of "antigravity-awesome-skills") | github.com/tjsndhu/aurem |
| mcpmarket: C++ Pro Development | Byte-identical to the one above | the same | the same |
| mcpmarket: C++ Professional Development | Byte-identical to the one above | the same | github.com/doriangallo/antigravity-awesome-skills-local |
| mcpmarket: C++ Code Reviewer | A review command with a severity scale and a verdict rule | None found (the content comes from ECC, which is MIT) | github.com/davidanthonyn/agent-skills |
| mcpmarket: C++ Project Cookiecutter | A scaffolder: `src/`, `test/`, three CMake files, GoogleTest | None found | github.com/armandli/get-skilled |
| mcpmarket: C++ STL Master | Containers, algorithms, ranges, iterator invalidation | Custom, all rights reserved | github.com/pluginagentmarketplace/custom-plugin-cpp |
| mcpmarket: C++ Testing and TDD | GoogleTest, CMake/CTest, coverage, sanitizers, flaky tests | MIT (ECC) | github.com/edward-h26/onepromptclaudecode |
| mcpmarket: C++ Core Coding Standards | A digest of the C++ Core Guidelines | MIT (ECC) | github.com/boyapati13/octo |
| `Skills/CPP/SKILL.md` (maintainer) | The same ECC coding-standards file | MIT (ECC) | |
| `Skills/CPP/SKILL (1).md` (maintainer) | "Modern C++ programming patterns and idioms" | No author or licence stated | |

The ten links are six distinct bodies of content: three of the market listings are the same `cpp-pro`
skill, and three more come from one project (ECC).

## What they cover, and where braniac-cpp covers it

| Topic | Found in | In braniac-cpp |
|---|---|---|
| Features of each standard, C++11 to C++26 | Scattered and thin everywhere: no source has C++11 or C++14 lists, C++23 is three items, and only one mentions C++26 | `cpp-standards` skill: one verified reference per standard (done) |
| Finding and respecting a repo's standard; feature-test macros | lowleveldevskills (partly) | `cpp-standards` skill and the `cpp-standard.md` rule (done) |
| C++ Core Guidelines rules | Core Coding Standards, maintainer's file | `cpp-coding-standards` skill, every rule number verified (done) |
| Ownership, RAII, move semantics, lambdas, error handling | Modern C++ Features, C++ Pro, maintainer's second file | `cpp-modern-idioms` skill (done) |
| Security: unsafe functions, hardening flags, sanitizers | lowleveldevskills, Code Reviewer | `rules/security.md` and `BRANIAC.md` (phase 1) |
| Review workflow, severity scale, verdict rule | Code Reviewer | Phase 2: the maintainer's `code-reviewer-cpp` skill; phase 3: the review command |
| Templates and metaprogramming in depth, concurrency and the memory model, allocators, cache and SIMD, performance | C++ Pro, lowleveldevskills | Phase 2: the maintainer's `advanced-cpp-engineering` and `low-latency-hpc-engineering` skills |
| Containers and algorithms in depth, iterator invalidation tables | STL Master | Summary in `cpp-modern-idioms`; the `cpp-stl` skill (0.3.0) |
| Testing: GoogleTest and Catch2, CTest, coverage, fuzzing, flaky tests | Testing and TDD, C++ Pro | The `cpp-testing` skill (0.3.0) |
| Build systems, package managers, static analysis, build speed | C++ Pro, lowleveldevskills | Commands in `BRANIAC.md`; the `cpp-build-tooling` skill (0.3.0) |
| Project scaffolding | Cookiecutter | Phase 5 (starter project and CLI), planned |
| Modules, coroutines | lowleveldevskills, C++ Pro | Feature tables in `references/cpp20.md` and `cpp23.md`; modules in `cpp-build-tooling` and `cpp-compilers-codegen` (0.3.0, 0.4.0); coroutines as an I/O abstraction in `cpp-low-latency-networking` (0.4.0) |
| Debuggers, profilers, binaries and linkers | lowleveldevskills | The `cpp-debugging`, `cpp-profiling-observability` and `cpp-compilers-codegen` skills (0.4.0) |
| Rust, Zig, bare-metal, kernel, GPU, eBPF, virtualization | lowleveldevskills | Out of scope for the C++ kit |

## Errors found in the sources

Recorded so they are not carried into this kit. These are findings from reading the sources' files; the
sources' own code was not compiled. What the kit says on the same subjects was verified separately.

**Wrong commands**

- `cmake --build build -- -Wall -Wextra -Wpedantic`: arguments after `--` go to the build tool (make or
  ninja), not to the compiler.
- `clang-tidy ... -- -std=c++17`: the trailing `--` makes clang-tidy ignore `compile_commands.json`, so
  the project's include paths, definitions and real standard are lost.
- `clang-tidy --checks='*'` with all warnings as errors: turns on every check family, including ones
  that contradict each other and ones meant for other code bases.
- `cmake_minimum_required(VERSION 3.14)` with `CMAKE_CXX_STANDARD 23`: CMake knows the value `23` only
  from 3.20.
- A scaffold whose library and test targets are commented out, so `ctest` runs nothing.

**Wrong or unsafe code**

- A class whose copy constructor reads a member before it is initialized (members are initialized in
  declaration order).
- Copy assignment that deletes the old buffer before allocating the new one: the object is left broken
  if the allocation throws.
- A coroutine `Generator` that destroys its handle in the destructor but can be copied (double
  destroy), and a `Task` whose stored handle dangles.
- A "lock-free" stack whose `pop` reads a node another thread may already have freed.
- A custom allocator that cannot work with `std::vector` as shown.
- Building a `std::vector` from `begin()` and `end()` of a `filter | take` pipeline, which is not a
  common range (the iterator and sentinel types differ).
- A specialised function template (the Core Guidelines say to overload instead, T.144).

**Wrong statements**

- An iterator-invalidation table that leaves out that `vector::push_back` invalidates every iterator
  when it reallocates, and leaves out rehashing of unordered containers altogether.
- "A header unit does not export macros" (it does; named modules do not).
- `std::async` "uses a thread pool" (not required by the standard; common implementations start a thread).
- `return local;` labelled as guaranteed elision (returning a named local is optional elision).
- `make_unique` listed under C++11 (C++14), a lambda's return type deduction listed as C++14 (C++11),
  and a "C++23" section that showed C++17 and C++20 features.
- Catch2 described as header-only (true of version 2, not of version 3).
- A coding-standards digest that made a data member `const` in one example and called that an
  anti-pattern (C.12) in another section, and named constants in ALL_CAPS against its own NL.9.

## What followed

The three skills proposed here were written in 0.3.0: `cpp-testing`, `cpp-stl` and `cpp-build-tooling`.
The maintainer's own skills were packaged and reviewed in the same release; their review logs are in
`docs/reviews/`.

Five loose guide files in the maintainer's folder (`modern-cpp.md`, `templates.md`, `concurrency.md`,
`memory-performance.md`, `build-tooling.md`) carry the same titles and content outline as the reference
files of the "C++ Pro" skill reviewed above. They were not installed: that skill's errors are listed in
this file, and its subjects are covered by `cpp-standards`, `cpp-stl`, `cpp-build-tooling`,
`advanced-cpp-engineering` and `low-latency-hpc-engineering`.

In 0.4.0 the topics this review had left open were covered: debuggers in `cpp-debugging`, profilers
in `cpp-profiling-observability`, binaries and linkers in `cpp-compilers-codegen`
(`references/binaries-and-linking.md`), and C++20 modules and `import std` in
`cpp-build-tooling` (`references/build-speed-and-modules.md`) and `cpp-compilers-codegen`
(`references/templates-modules-cross.md`). Coroutines have no skill of their own: they are covered as
a C++20 feature in `cpp-standards` (`references/cpp20.md`) and as an I/O abstraction, with what their
frames allocate, in `cpp-low-latency-networking` (`references/asio-coroutines-frameworks.md`). The
0.4.0 skills also used the `low-level-dev-skills` pack reviewed above as a topic checklist; the
errors found in it are in the review logs in `docs/reviews/`.
