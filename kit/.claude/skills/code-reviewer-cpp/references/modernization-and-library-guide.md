# Modernization & Library Guide

Two different kinds of recommendation live in this file, and the review report must keep them
distinct:

- **Objective upgrades** — RAII, smart pointers, `span`, `concepts`. Report these as findings; not
  adopting them has a real, nameable cost.
- **Deliberate choices** — which formatting or hash-map library, whether to adopt Abseil. Report
  these as suggestions in the modernization-opportunities table, not as defects. A team that
  prefers `iostream` to `{fmt}` has not made a mistake.

Always confirm the project's actual standard before recommending a standard-library feature —
check `CMAKE_CXX_STANDARD` or the `-std=`/`/std:` flag in `compile_commands.json`
(`.claude/rules/cpp/cpp-standard.md`), not the newest standard you know. The "Since" column is the
language standard; the standard library the project ships with must have the feature too
(`.claude/skills/cpp-standards/SKILL.md` has the support tables).

C++23 is the current published standard. **C++26 is a draft** as of November 2026: its first
ballot was not approved and a second one is pending
(`.claude/skills/cpp-standards/references/cpp26.md`). The draft contains compile-time reflection
(the `^^` operator), contracts (`pre`/`post`/`contract_assert`), `std::execution`, and erroneous
behaviour instead of undefined behaviour for reads of uninitialized automatic variables. Among the
released compilers on that date, GCC 16 has most of the language features (reflection needs
`-std=c++26 -freflection`), Clang 23 has neither reflection nor contracts, MSVC 19.51 has none of
the C++26 language features, and no standard library ships `std::execution`. Treat C++26 features
as notes for a repo that already builds as C++26, never as default fixes.

## Pattern-to-replacement map

| Legacy pattern | Modern replacement | Since | Migration note |
|---|---|---|---|
| Raw `new`/`delete` pairs | `std::make_unique` (C++14) / `std::make_shared` (C++11), or a container that owns the object | C++11/14 | Usually mechanical; clang-tidy's `modernize-make-unique` and `modernize-make-shared` offer fix-its for the direct cases |
| C-style array / pointer+length pair at an API boundary | `std::span<T>` | C++20 | A pointer and a length, no ownership. `operator[]` is not bounds-checked by the standard through C++23; the libraries check it in their hardened modes (`-D_GLIBCXX_ASSERTIONS` for libstdc++, `_LIBCPP_HARDENING_MODE` for libc++) |
| `boost::optional` / sentinel values (`-1`, `nullptr`-as-"none") | `std::optional<T>` | C++17 | `optional<T&>` is ill-formed through C++23 (the C++26 draft adds it) — use `optional<reference_wrapper<T>>` or a pointer deliberately |
| Error-code out-param, or exceptions for expected failure | `std::expected<T, E>` | C++23 | Needs a C++23 build and a library that has `<expected>`: libstdc++ 12, libc++ 16, MSVC 19.33 (cppreference compiler support table) |
| Manual `printf`/`iostream` formatting | `std::format` (C++20) / `std::print` (C++23), or `{fmt}` pre-C++20 | C++20/23 (or `{fmt}` earlier) | The format string is checked against the argument types during compilation, so a mismatch is a compile error instead of undefined behaviour as with `printf` |
| Hand-rolled JSON/XML/config parser | `nlohmann::json` (general use), `simdjson` (parsing speed is its stated goal; measure on your data), RapidJSON (its last tagged release, 1.1.0, is from 2016; development continues on the main branch) | Third-party | Don't hand-roll a parser for a well-known format; check licence and maintenance before adding a dependency |
| Hand-rolled thread management | `std::jthread` for simple owned threads; a maintained pool (`BS::thread_pool`, oneTBB) for task parallelism | C++20 (`jthread`) | `jthread` requests stop and joins in its destructor and carries a `stop_token` for cooperative cancellation. `std::execution` (senders and receivers) is in the C++26 draft and no standard library ships it as of November 2026; the reference implementation is the separate stdexec library |
| SFINAE / tag dispatch | `concepts` / `requires` clauses | C++20 | Same constraint, stated in the declaration, and a diagnostic that names the unsatisfied requirement; migrate opportunistically, not urgently |
| The `range-v3` library | `std::ranges` / views | C++20 | range-v3 was the basis for `std::ranges`; C++20 took the concepts, the constrained algorithms and a first set of views, C++23 added more (`ranges::to`, `zip`, `chunk`, `enumerate` and others). Check library support per view, and keep range-v3 for what the project's standard does not have |
| Macro-based constants or type switches | `constexpr` and `enum class` (C++11), `if constexpr` (C++17), templates | C++11/17 | Names obey scope and have a type; a debugger can show them |
| Manual visitor boilerplate over a closed type set | `std::variant` + `std::visit` (overload-set pattern) | C++17 | Only when the set of alternatives is closed and known at compile time — otherwise this is the wrong tool |
| `void*` + manual cast for "any type" | `std::any` (type-erased single value), `std::variant` (closed set), or templates/concepts (compile-time polymorphism) | C++17/20 | Choose based on whether the set is closed and known at compile time |
| In-house thread-safe async logger | `spdlog` (or the project's existing standard) | Third-party | Don't hand-roll thread-safe async logging; it is a well-solved, easy-to-get-subtly-wrong problem |
| Manual per-field `to_string`/serialization switch statements | C++26 draft reflection (`^^`/splicing) | C++26 (draft) | Not a recommendation for a repo that does not already build as C++26: among released compilers only GCC 16 has it, behind `-freflection` |
| Boost utilities the standard has absorbed (`boost::shared_ptr`, `boost::function`, `boost::optional`, `boost::filesystem`) | `std::shared_ptr` and `std::function` (C++11), `std::optional` and `std::filesystem` (C++17) | Varies (C++11–C++17) | Migrate once the minimum supported standard covers it; the interfaces are close but not identical, so it is a change to test, not a rename; keep Boost for what the standard hasn't absorbed (e.g. `boost::multi_index`) |

## Deliberate-choice libraries worth naming (suggest, don't mandate)

- **Abseil** (`absl::flat_hash_map`, `absl::StatusOr`, `absl::Span`) — worth adopting when a
  project needs open-addressing hash containers or status-object error handling and already
  accepts the dependency weight. Whether `absl::flat_hash_map` is faster than
  `std::unordered_map` for a given workload is something to measure; it does not keep pointers and
  references to elements stable across a rehash, which `std::unordered_map` does.
- **{fmt}** — describes itself as an implementation of C++20 `std::format` and C++23 `std::print`;
  it gives the same interface to a codebase pinned below C++20.
- **Catch2 / GoogleTest** — if the project has no test framework at all, this is closer to an
  objective gap than a style choice; note it as a finding, not a suggestion.

## A short worked example — the shape a report entry should take

Not a fix in isolation; a fix with cost and payoff stated, matching `review-report-format.md`'s
modernization table:

| Current pattern | Recommended replacement | Effort | Payoff |
|---|---|---|---|
| Output param `bool Parse(const std::string&, Config&)` used across 40 call sites | `std::optional<Config> Parse(const std::string&)` | M — mechanical per call site, but 40 of them | The failure is part of the return type instead of a second channel; mark the function `[[nodiscard]]` (C++17) so that dropping the result is diagnosed. Reading an empty `optional` with `*` is still undefined behaviour, so the call sites keep their check. The effort letter is an estimate for this example, not a measured figure |
