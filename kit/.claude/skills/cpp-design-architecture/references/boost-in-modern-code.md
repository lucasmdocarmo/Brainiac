# Boost in a modern code base

Many Boost libraries became the standard library; others still have no standard equivalent, or
are better for a latency-critical path than what the standard offers. This file says which is
which for Boost 1.92.0 (released 2026-08-12, the current release on 2026-11-30; 1.93.0 is in
beta), with the standard and library versions
that decide the question. The rule from the kit stays: a repository that already uses Boost (or
does not) keeps its choice, and a new dependency is added only after checking who maintains it, its
licence and its known vulnerabilities (`.claude/rules/cpp/security.md`). Migration of absorbed
utilities in reviews: `.claude/skills/code-reviewer-cpp/references/modernization-and-library-guide.md`.

## Contents

1. Still the right choice
2. Superseded by the standard
3. Migrations that are not renames
4. Using Boost on a hot path
5. Sources

## 1. Still the right choice

No standard equivalent exists, or the standard one arrives in a version the repository cannot use.

| Library | What it gives | Standard situation (2026-11-30) |
|---|---|---|
| **Asio** | sockets, timers, executors, coroutine support; an io_uring back-end on Linux | no networking in C++23 or the C++26 draft; `std::execution` is in the C++26 draft and shipped by none of libstdc++, libc++ or the Microsoft STL. Details: `.claude/skills/cpp-low-latency-networking/references/asio-coroutines-frameworks.md` |
| **Beast**, **JSON**, **URL**, **Redis**, **MySQL**, **MQTT5** | HTTP and WebSocket, JSON, URLs, database and broker clients built on Asio | none |
| **Container** | `static_vector` (fixed capacity in the object, never allocates; throws `bad_alloc` when full by default), `small_vector` (in-place buffer, then the heap), `flat_map`/`flat_set`, `devector`, `stable_vector` | `std::flat_map` (C++23) is in libstdc++ 15, libc++ 20 and MSVC 19.51, and stores keys and values in two separate arrays where Boost stores pairs; `std::inplace_vector` (C++26 draft) is only in libstdc++ 16; there is no standard `small_vector` |
| **Unordered** | `unordered_flat_map` and `unordered_node_map` (open addressing, since 1.81), `concurrent_flat_map` (since 1.83) | `std::unordered_map` is node-based; the open-addressing maps give up pointer stability under rehashing and the bucket interface (Boost's compliance notes) |
| **Lockfree** | `spsc_queue` (wait-free), `queue`, `stack`, `spsc_value`, and since 1.92 `mpsc_weak_queue` and `bounded_ticket_queue`; capacity fixed at compile time with `capacity<N>` | none; the hand-written alternatives and their proofs are in `.claude/skills/cpp-lock-free-concurrency/references/libraries.md` |
| **Intrusive** | containers that link objects you own, so insertion never allocates | none |
| **Multi-Index**, **Bimap**, **ICL**, **Circular Buffer** | one set of elements with several indexes; two-way maps; interval sets and maps; a ring buffer with a container interface | none |
| **Interprocess** | shared memory, memory-mapped files, process-shared synchronisation | none |
| **Program Options** | command-line and configuration-file parsing | none |
| **Signals2** | thread-safe signals and slots | none; its cost and semantics are in `patterns.md`, section 3 |
| **Scope** (since 1.85) | `scope_exit`, `scope_fail`, `scope_success`, `defer_guard`, `unique_resource` | only `std::experimental::scope_exit` and friends (Library Fundamentals TS v3), shipped by libstdc++ and not by libc++ 23 or MSVC 19.51 |
| **Variant2** | a `variant` that is never valueless (double storage when an alternative's move may throw) | `std::variant` (C++17) can become valueless by exception |
| **Outcome**, **LEAF**, System's `result<T>` | error handling without exceptions, before C++23 | `std::expected` (C++23: libstdc++ 12, libc++ 16, MSVC 19.33) |
| **PFR**, **Describe** | member-by-member access to aggregates without macros (PFR, C++14, C++20 recommended for member names); macro-based description of structs and enums (Describe) | static reflection is in the C++26 draft, implemented by GCC 16 behind `-freflection` only (`.claude/skills/cpp-templates-generic-programming/references/compile-time-programming.md`) |
| **Mp11**, **Hana** | type-list and heterogeneous-sequence metaprogramming | language features cover much of it (folds, pack indexing in the C++26 draft) |
| **Math**, **Multiprecision**, **Decimal** (since 1.91) | special functions and statistics; big integers and floats; IEEE 754 decimal floating point | `<cmath>` special functions (C++17) only; no decimal type |
| **Hash2** (1.88), **Bloom** (1.89), **Container Hash** | an extensible hashing framework; Bloom filters; `hash_combine` and hashing of standard types | `std::hash` has no combinator and no `std::tuple` specialisation (`functional-techniques.md`, section 6) |
| **Static String** | a fixed-capacity string stored in the object | none (`std::string`'s small buffer is 15 or 22 characters depending on the library) |
| **Stacktrace** | stack traces | `std::stacktrace` (C++23): libstdc++ 12 partial and 14, MSVC 19.34, not in libc++ according to the cppreference table |
| **Endian**, **Charconv** | endian-typed integers and buffers; `<charconv>` for C++11 libraries | `std::endian` (C++20) and `std::byteswap` (C++23) cover byte order; `std::to_chars`/`from_chars` (C++17) arrived in each library for integers first and for floating point later (see the cppreference table for the library in use) |

A compiled example of the containers that matter most on a hot path, built against Boost 1.92.0 on
GCC 16.2 and Clang 23.1 (libstdc++ and libc++), and run, also under AddressSanitizer and
UndefinedBehaviorSanitizer. Compiler Explorer offers no Boost for MSVC, so it was not built there.

```cpp
// C++20
#include <boost/container/small_vector.hpp>
#include <boost/container/static_vector.hpp>
#include <boost/lockfree/spsc_queue.hpp>
#include <boost/unordered/unordered_flat_map.hpp>
#include <boost/version.hpp>
#include <cassert>
#include <cstdint>

static_assert(BOOST_VERSION >= 109200, "written against Boost 1.92");

struct Fill { std::uint64_t order_id; std::int64_t qty; };

int main() {
    // Fixed capacity inside the object; push_back beyond 8 throws instead of allocating.
    boost::container::static_vector<Fill, 8> fills;
    fills.push_back({1, 100});

    // Small-buffer vector: the first 4 elements live inside the object, then it allocates.
    boost::container::small_vector<std::int64_t, 4> legs{10, 20};
    legs.push_back(30);

    // Open-addressing hash map; reserve up front so the steady state does not rehash.
    boost::unordered_flat_map<std::uint64_t, std::int64_t> open_qty;
    open_qty.reserve(1024);
    open_qty[1] = 100;

    // Bounded single-producer single-consumer queue with the capacity fixed at compile time.
    // push and pop report full and empty; the calls stay outside assert so NDEBUG keeps them.
    boost::lockfree::spsc_queue<Fill, boost::lockfree::capacity<1024>> q;
    if (!q.push(fills.front())) return 1;  // full: the stream's back-pressure policy decides
    Fill out{};
    if (!q.pop(out)) return 1;
    assert(out.order_id == 1);

    assert(fills.size() == 1 && legs.size() == 3 && open_qty.at(1) == 100);
}
```

## 2. Superseded by the standard

Use the standard version once the repository's standard and toolchain have it
(`.claude/skills/cpp-standards/SKILL.md`):

| Boost | Standard replacement | Since |
|---|---|---|
| Smart Ptr (`shared_ptr`, `weak_ptr`, `scoped_ptr`) | `std::shared_ptr`, `std::weak_ptr`, `std::unique_ptr` | C++11 (Boost's `intrusive_ptr` and `local_shared_ptr` have no standard equivalent) |
| Function, Bind, Lambda | `std::function`, lambdas; `std::move_only_function` (C++23, not in libc++ 23.1) | C++11 / C++14 |
| Tuple, Array, Ratio, Chrono | `std::tuple`, `std::array`, `std::ratio`, `<chrono>` (calendars and time zones in C++20) | C++11 |
| Thread | `std::thread`, `std::mutex`, `std::condition_variable` (C++11); `std::jthread` and `std::stop_token` (C++20: libstdc++ 10, libc++ 20, MSVC 19.28); latches, barriers, semaphores (C++20) | C++11 / C++20 |
| Atomic | `std::atomic` (C++11), `std::atomic_ref` and `wait`/`notify` (C++20) | C++11 / C++20 |
| Optional, Variant, Any | `std::optional`, `std::variant`, `std::any` | C++17 |
| Filesystem | `std::filesystem` | C++17 |
| Lexical Cast | `std::to_chars`, `std::from_chars` (no locale, no allocation) | C++17 |
| Format | `std::format` (libstdc++ 13, libc++ 17, MSVC 19.29), `std::print` (C++23) | C++20 |
| Type Traits, Static Assert, Assign | `<type_traits>`, `static_assert`, initializer lists | C++11 |
| MPL | Boost.Mp11, or the language's variadic templates and folds | (Boost) |
| Coroutine | deprecated by its own documentation in favour of Boost.Coroutine2; C++20 coroutines with Asio or Cobalt (Boost 1.84) | C++20 |

Removed in current Boost, which old code and older books still use: Asio's `io_service` alias and
`io_context::work` were removed in Asio 1.33.0, shipped with Boost 1.87 (released 2024-12-12).
Compiling `boost::asio::io_service` or `boost::asio::io_context::work` against Boost 1.92.0 fails on
GCC 16.2 ("is not a member of"); `io_context` and `make_work_guard` are the replacements.

## 3. Migrations that are not renames

The interfaces are close, the semantics are not always the same; migrate with the characterisation
tests of `refactoring-legacy.md` in place:

- **`boost::variant` versus `std::variant`.** Boost.Variant guarantees it is never empty, using a
  temporary heap backup when an assignment throws (its design documentation); `std::variant` can
  become valueless by exception instead. Code that relied on "never empty" needs Variant2 or a
  check of `valueless_by_exception()`.
- **Boost.Thread versus the standard threads.** Boost.Thread has interruption points; the standard's
  equivalent is the cooperative `std::stop_token` of `std::jthread` (C++20), which code must poll.
- **Boost.Filesystem versus `std::filesystem`.** Boost.Filesystem has had two major versions of its
  path semantics (v3 and v4) and keeps deprecating and removing APIs (Boost 1.85 and 1.92 release
  notes); compare behaviour on the paths the program actually handles.
- **Format strings.** Boost.Format uses `printf`-style placeholders, `std::format` uses `{}`; the
  conversion is mechanical but not textual. clang-tidy 23.1's `modernize-use-std-print` converts
  `printf`-family calls and `modernize-use-std-format` converts `absl::StrFormat` (other functions
  only through its configuration options); neither knows Boost.Format's `%` operator syntax.

## 4. Using Boost on a hot path

- **Prefer the components that make allocation explicit**: `static_vector` (throws instead of
  allocating), `small_vector` (allocates only past N), `lockfree` structures with `capacity<N>` or
  `fixed_sized`, intrusive containers. The Lockfree documentation itself notes that the node-based
  structures allocate from the operating system when their pool is exhausted unless configured
  fixed-size, and that allocation is not lock-free.
- **Reserve open-addressing maps at start-up**: a rehash moves every element and, for the flat maps,
  invalidates every pointer and reference.
- **Signals2 takes a mutex per call**; keep it off the hot path (`patterns.md`, section 3).
- **Asio on a hot path** means one thread per `io_context`, no strand hopping per message, and the
  allocation behaviour of handlers and coroutines checked
  (`.claude/skills/cpp-low-latency-networking/SKILL.md`).
- **Compile time**: many Boost libraries are header-only and template-heavy; measure their share of
  the build (`.claude/skills/cpp-templates-generic-programming/references/compile-cost-and-diagnostics.md`).
- **Minimum standards are rising**: the Boost 1.92 release notes say it is the last release in which
  Heap and Lockfree support C++14; later releases require C++17.

## 5. Sources

Checked on 2026-11-30:

- Boost release notes (boost.org/releases): 1.81.0 (`unordered_flat_map`), 1.83.0
  (`concurrent_flat_map`), 1.84.0 (Cobalt, Redis), 1.85.0 (Charconv, Scope; Filesystem deprecations),
  1.87.0 (Asio removals, released 2024-12-12), 1.88.0 (Hash2, MQTT5), 1.89.0 (Bloom), 1.90.0
  (OpenMethod), 1.91.0 (Decimal), 1.92.0 (Lockfree additions; Heap and Lockfree C++14 notice).
- Boost 1.92.0 documentation: library list; Container "Non-standard containers" (static_vector,
  small_vector, flat containers compared with `std::flat_map` and `std::inplace_vector`); Lockfree
  introduction; Unordered introduction and compliance; Scope; Signals2 thread-safety; Variant2;
  Variant "Never-Empty Guarantee"; Coroutine overview (deprecation notice); Asio revision history
  (1.33.0); System (`result<T>`); PFR.
- cppreference compiler-support tables for C++17, C++20, C++23 and C++26.
- Compiled on Compiler Explorer against Boost 1.92.0: the example above (GCC 16.2, Clang 23.1 with
  libstdc++ and libc++, plain and under the sanitizers), and the removed Asio names (GCC 16.2).
- Book consulted for topics: *Learning Boost C++ Libraries* (Packt, 2015). It targets the Boost
  releases of 2015; its uses of `io_service`, `io_service::work` and Boost.Coroutine no longer
  compile or are deprecated in Boost 1.92 (see the kit's review log for this skill).
