---
name: cpp-stl
description: Correct use of the C++ standard library from C++11 to C++23, with C++26 additions marked as draft - choosing a container and the complexity the standard guarantees, the exact iterator, pointer and reference invalidation rules per container and operation, element requirements and exception guarantees, associative and unordered containers (lookup, heterogeneous lookup, node handles, comparators and hashes), erasing, the algorithm families and their preconditions, ranges and views, strings and string_view, charconv and format, optional, variant, expected and the function wrappers, allocators and PMR. Use when writing or reviewing code that uses standard containers, iterators, algorithms, ranges, strings or utilities, when a bug smells of a dangling iterator or reference, or when you need to know what the standard guarantees rather than what one implementation happens to do.
---

# The C++ standard library: containers, algorithms, ranges, strings, utilities

This skill states what the standard guarantees and what it leaves to the implementation. Every
complexity, invalidation rule and signature was checked against cppreference and the working draft
(eel.is/c++draft) on 2026-11-25 and 2026-11-26, and the version-sensitive ones again on 2026-11-30
(library support by feature-test macro probes and compiles); each reference file lists its sources. Every example is
a complete program that was compiled without warnings and run on GCC 16.2 (libstdc++ 16), Clang 23.1
(with libstdc++ 15 and with libc++ 23) and MSVC 19.51, at the standard on its first line
(`-Wall -Wextra -Wpedantic -Werror`, `/W4 /WX /permissive-`). Where a library lacks a feature, the text
next to the example says so.

Before using anything here, find the standard the target builds with (`.claude/skills/cpp-standards/SKILL.md`).
A tag such as (C++20) means the feature does not exist below that standard. C++26 is a draft.

## Reference files

| File | Read it for |
|---|---|
| `references/invalidation.md` | the invalidation tables: every container, every modifying operation, iterators against pointers and references, `end()`, node handles |
| `references/containers.md` | choosing a container, complexity guarantees, guaranteed layout, `span` / `flat_map` / `mdspan` / `inplace_vector`, element requirements, exception guarantees, `emplace` against `push_back`, `reserve` against `resize`, associative interfaces, heterogeneous lookup, comparators, hashes, erasing |
| `references/algorithms.md` | the algorithm families with preconditions, complexity and stability; the numeric folds; projections; parallel execution policies |
| `references/ranges-and-views.md` | views and their lifetime, borrowed ranges and `dangling`, which views cache, const iteration, `views::common`, `ranges::to`, the C++23 views and where they are implemented |
| `references/strings-and-utilities.md` | `string` and `string_view`, `<charconv>`, `<format>` and `std::print`, `optional`, `variant`, `any`, `expected`, `tuple` and `pair`, the function wrappers, smart pointers in brief |
| `references/allocators-and-pmr.md` | allocator propagation, `std::pmr` containers and memory resources, their lifetime rules |

## 1. Choose the container by the guarantee you need

| Need | Container | The guarantee |
|---|---|---|
| The default | `vector` | contiguous; `push_back` amortised constant; index constant |
| Size fixed at compile time | `array` (C++11) | contiguous, no allocation |
| Push and pop at both ends | `deque` | constant at both ends; pushing keeps pointers and references |
| Addresses stable under insert and erase anywhere; splicing | `list`, `forward_list` (C++11) | constant insert and erase at an iterator; nothing else invalidated |
| Sorted keys, range queries | `map`, `set` | logarithmic find, insert, erase; insertion invalidates nothing |
| Lookup by key, no order | `unordered_map`, `unordered_set` (C++11) | constant on average, linear in the worst case; a rehash invalidates iterators only |
| Mostly lookups over sorted data | `flat_map`, `flat_set` (C++23) | logarithmic find; linear insert and erase |
| Bounded size, no allocation | `inplace_vector` (C++26 draft) | elements inside the object |
| A parameter over contiguous data | `span` (C++20), `string_view` (C++17) | does not own; the owner must outlive it |

The full table, with what is implementation-defined, is in `references/containers.md`. Complexity says
how cost grows; it does not say which container is quicker for your sizes. Measure that. On a hot
path also count allocations: node-based containers allocate once per element, a `deque` of elements
larger than 8 bytes does too on the MSVC STL, and growth reallocates (measured numbers and what to do
in `references/containers.md`, "On a hot path").

## 2. Know what invalidates

The short form. The exact tables, operation by operation, are in `references/invalidation.md`; read
them before keeping an iterator, pointer, reference, `span` or `string_view` across a modifying call.

| Container | Insertion | Erasure |
|---|---|---|
| `vector`, `string` | everything, if the capacity changed; otherwise from the insertion point on | from the first erased element on |
| `deque` | all iterators; pointers and references survive insertion at an end only | at an end: only the erased elements; in the middle: everything |
| `list`, `forward_list`, `set`, `map` | nothing | only the erased elements |
| `unordered_*` | all iterators if it rehashed; never pointers or references | only the erased elements |
| `flat_map`, `flat_set` (C++23) | as the underlying `vector` | as the underlying `vector` |

`swap` keeps iterators, pointers and references valid (they follow the elements to the other
container), except for `array`, `string` and `inplace_vector`.

## 3. Rules

### Containers

- **Re-acquire iterators, pointers, references and views after any call that can invalidate them.**
  Use the iterator returned by `insert` and `erase`. Hold an index or a key across growth.
  Reason: an invalidated iterator is undefined behaviour and often appears to work.
- **Declare move constructors `noexcept`.** A `vector` that reallocates copies the elements of a
  copyable type whose move constructor may throw, to keep `push_back`'s strong guarantee.
- **`reserve` changes the capacity, `resize` changes the size.** Indexing reserved-but-empty storage
  is undefined behaviour. `shrink_to_fit` is a request the library may ignore.
- **Use `emplace_back` when you pass constructor arguments, `push_back` when you pass an object.**
  `emplace_back` also calls explicit constructors, so it compiles mistakes `push_back` rejects, and
  `emplace_back(new T)` into a vector of smart pointers leaks if the vector throws.
- **Do not use `vector<bool>` where you need `bool&`, `bool*` or contiguous storage.** It is a
  separate specialization whose `operator[]` returns a proxy object.
- **Check an index that comes from outside.** `operator[]` out of range is undefined behaviour;
  `at()` throws `std::out_of_range`.

### Associative and unordered containers

- **`map::operator[]` inserts.** In a read path use `find`, `contains` (C++20) or `at`.
- **Look up once.** Keep the iterator from `find`; use `try_emplace` or `insert_or_assign` (C++17)
  in place of "find, then insert".
- **The comparison must be a strict weak ordering**, and equal keys must hash equal. Breaking either
  is undefined behaviour. Never `<=`; compare several fields with `std::tie` or `<=>`.
- **Use a transparent comparison (`std::less<>`, C++14) to look up without building a key**; for
  unordered containers (C++20) both the hash and the equality need `is_transparent`.
- **Never modify the part of an element that the ordering or the hash depends on.** To change a key,
  `extract` the node (C++17), change it and insert it again.
- **Never rely on the iteration order of an unordered container**, or on `std::hash` values being
  the same in another run of the program.

### Erasing

- **`std::erase` / `std::erase_if` (C++20); before that, `c.erase(std::remove_if(...), c.end())`.**
  `std::remove` alone erases nothing.
- **In a hand-written loop, continue from the iterator `erase` returns.**
- **Never insert into or erase from a container inside a range-`for` over it.**

### Algorithms

- **Prefer a named algorithm to a hand-written loop** (C++ Core Guidelines P.3, ES.1): it states the
  intent and has a specified complexity.
- **Check the precondition.** Binary searches and the set and merge algorithms need ranges sorted
  by the same ordering you pass. A range that is not ordered that way is undefined behaviour, not a
  wrong answer.
- **`sort` is not stable; `stable_sort` is.** `nth_element` and `partial_sort` do less work when you
  do not need the whole order.
- **The type of `accumulate`'s initial value is the type of the result.** `0` with a range of
  `double` converts to `int` at every step.
- **`reduce` (C++17) may group and reorder**: use it only with an operation that is associative and
  commutative. `accumulate` is a strict left fold.
- **Give the output room.** `copy`, `transform` and the set algorithms write through the output
  iterator without checking; size the destination or use `std::back_inserter`.
- **An execution policy (C++17) is a promise that the element access functions do not race.** With
  `par` you synchronise shared state yourself; with `par_unseq` and `unseq` you must not call a
  library function that synchronizes with another call, such as locking a mutex (allocation is
  exempt in the standard, but it is still a cost to keep out of the loop). An exception that escapes
  calls `std::terminate`.

### Ranges and views (C++20)

- **A view does not keep its range alive.** Do not return a view of a local container or store one
  beyond the container's life. An rvalue container piped into an adaptor is moved into the view;
  an lvalue is referenced.
- **`ranges::dangling` is the library refusing to hand you a dangling iterator.** Give the algorithm
  an lvalue or a borrowed range (`span`, `string_view`, `subrange`).
- **Pass views by value or forwarding reference, not by `const&`.** `filter` (over a forward range),
  `drop_while`, `chunk_by` and `split` cache `begin()` and cannot be iterated when `const`.
- **Do not modify elements through a `filter` view so that they stop matching the predicate**, and
  do not change the underlying container between two traversals of a caching view.
- **To build a container from a view use `std::ranges::to` (C++23)**, or `views::common` (C++20) when
  the iterator-pair constructor is all you have and `begin()` and `end()` have different types.

### Strings

- **`string_view` does not own and is not null-terminated.** Never bind it to a temporary `string`,
  never pass `data()` to a function that expects a C string.
- **Parse and format numbers with `<charconv>` (C++17) when the text is machine-readable.**
  `from_chars` and `to_chars` do not use the locale, do not allocate and do not throw; check both
  `ec` and `ptr`. `stoi` throws and skips leading whitespace; `to_string` for floating point
  (before C++26) follows the current C locale.
- **Use `std::format` (C++20) or `std::print` (C++23) in place of `printf` and stream chains**: the
  format string is checked at compile time.
- **Do not rely on the small-string optimisation.** Its existence and size are not specified. On a
  hot path, know your library's limit: an empty `std::string` had a capacity of 15 characters in
  libstdc++ 16 and the MSVC STL 19.51 and 22 in libc++ 23, and one character more allocated
  (measured, `references/strings-and-utilities.md`).

### Utilities

- **Check before you dereference.** `*opt` and `*exp` on an empty object are undefined behaviour;
  `value()` throws. `std::get` on the wrong alternative throws; `std::get_if` returns null.
- **`optional`, `variant` and `expected` hold their value inside the object.** `any` and `function`
  may allocate.
- **`std::function` requires a copyable target and throws when called empty;
  `move_only_function` (C++23) takes move-only targets and is undefined behaviour when called empty;
  `function_ref` (C++26 draft) owns nothing.**
- **`auto [a, b] = pair;` copies the whole object and binds to the copy.** Write `auto& [a, b]` or
  `const auto& [a, b]` (C++17) to bind to the original.

### Allocators

- **A memory resource must outlive every container and element that uses it.** Declare the buffer,
  then the resource, then the containers, so destruction runs in the reverse order.
- **A copy of a `pmr` container uses the default resource, not the source's resource.** Pass the
  resource explicitly when copying into an arena.

## 4. Common misuse bugs

| Bug | Why it is wrong | Correct form |
|---|---|---|
| `for (auto& x : v) v.push_back(x);` | a reallocation invalidates the loop's iterators and `x` | loop over the original size by index |
| `auto& first = v.front(); v.push_back(1); use(first);` | `first` dangles after a reallocation | take the reference after the push, or `reserve` first |
| `for (auto it = m.begin(); it != m.end(); ++it) if (p(*it)) m.erase(it);` | `it` is invalid after `erase` | `it = m.erase(it)` or `std::erase_if` (C++20) |
| `std::remove(v.begin(), v.end(), x);` with no `erase` | removes nothing; the tail holds unspecified values | `std::erase(v, x)` (C++20) or erase-remove |
| `if (m[key] == 0)` as a lookup | inserts `key` | `m.find(key)`, `m.contains(key)` (C++20) |
| `std::lower_bound` on unsorted data, or data sorted by another ordering | undefined behaviour | sort with the same comparison first |
| `std::sort(l.begin(), l.end())` on a `list` | needs random access iterators; does not compile | `l.sort()` |
| a comparator written with `<=` | not a strict weak ordering: undefined behaviour | `<`, `std::tie`, `<=>` |
| `std::accumulate(d.begin(), d.end(), 0)` over `double` | folds in `int` | `0.0` |
| `std::string_view sv = make_string();` | views a destroyed temporary | keep the `std::string`, then view it |
| `auto it = std::ranges::find(make_vector(), x); *it;` | the result is `ranges::dangling`; does not compile | name the vector first |
| returning `views::filter(local, p)` from a function | the view refers to a destroyed local | return a container (`ranges::to`, C++23) |
| `void f(const auto& view)` iterating a `filter` view | no `const` `begin()`; does not compile | take the view by value |
| `std::stoi(input)` unguarded | throws on bad input, accepts trailing characters | `std::from_chars`, check `ec` and `ptr` |
| `printf("%s", sv.data())` | the view may not be null-terminated | `std::format("{}", sv)`, or `"%.*s"` with the size |
| `*opt` unchecked | undefined behaviour when empty | `if (opt)`, `value_or`, `and_then` (C++23) |
| returning a `std::pmr::vector` built on a local arena | the storage dies with the arena | use a resource that outlives the result |

The correct forms, compiled and run:

```cpp
// C++20
#include <algorithm>
#include <cassert>
#include <charconv>
#include <cstddef>
#include <functional>
#include <map>
#include <numeric>
#include <optional>
#include <ranges>
#include <string>
#include <string_view>
#include <system_error>
#include <vector>

std::optional<int> parse_int(std::string_view text) {
    int value = 0;
    const char* const end = text.data() + text.size();
    const auto [ptr, ec] = std::from_chars(text.data(), end, value);
    if (ec != std::errc{} || ptr != end) {   // not a number, out of range, or trailing characters
        return std::nullopt;
    }
    return value;
}

int main() {
    // Growing while traversing: an index and the original size, never an iterator or a reference.
    std::vector<int> values{1, 2, 3};
    const std::size_t original = values.size();
    for (std::size_t i = 0; i < original; ++i) {
        values.push_back(values[i] * 10);
    }
    assert(values.size() == 6 && values[5] == 30);

    // Removing by predicate: one call.
    std::erase_if(values, [](int value) { return value >= 20; });
    assert((values == std::vector<int>{1, 2, 3, 10}));

    // Reading a map without inserting.
    const std::map<std::string, int> limits{{"low", 1}};
    assert(limits.find("high") == limits.end() && !limits.contains("high") && limits.size() == 1);

    // Binary search with the ordering the range was sorted by.
    std::ranges::sort(values, std::greater{});
    assert(std::ranges::binary_search(values, 10, std::greater{}));

    // accumulate folds in the type of the initial value.
    const std::vector<double> weights{0.5, 0.25, 0.25};
    assert(std::accumulate(weights.begin(), weights.end(), 0.0) == 1.0);

    // A view over a named container that outlives it.
    const std::vector<int> owner{4, 8, 15};
    auto even = owner | std::views::filter([](int value) { return value % 2 == 0; });
    assert(std::ranges::distance(even) == 2);

    // An algorithm on an lvalue returns a usable iterator.
    const auto largest = std::ranges::max_element(owner);
    assert(*largest == 15);

    // Parsing with from_chars: errors come back as values.
    assert(parse_int("42") == 42 && !parse_int("42x") && !parse_int("99999999999") && !parse_int(" 42"));

    // Own the string, then view it.
    const std::string file = std::string("data") + ".bin";
    const std::string_view name = file;
    assert(name.ends_with(".bin"));
}
```

## 5. Library support for the newer features

Confirmed by compiling on the four configurations above. A number is the first version from the
cppreference support tables; "yes" means it compiled here without a version being looked up; "no"
means the header or name is missing in that library version.

| Feature | Standard | libstdc++ | libc++ 23 | MSVC 19.51 |
|---|---|---|---|---|
| `<ranges>`, `<span>`, `<format>`, `std::erase_if`, `contains` | C++20 | yes | yes | yes |
| Heterogeneous lookup in unordered containers | C++20 | 11 | yes (12) | yes |
| Parallel algorithms, `<execution>` | C++17 | 9; its manual says they depend on Intel TBB and need `-ltbb`; without the TBB headers, GCC 10 and later run them sequentially | only with `-fexperimental-library` | yes |
| `std::expected`, `std::print`, `ranges::to` | C++23 | 12, 14, 14 (container `from_range` constructors: 15) | yes | yes |
| `string::contains` | C++23 | yes | yes | yes |
| `views::zip`, `enumerate`, `stride`, `join_with`, `chunk_by`, `repeat`, `as_rvalue`, `adjacent` | C++23 | 13 | yes | yes |
| `views::chunk`, `slide`, `cartesian_product`, `as_const` | C++23 | 13 | no | yes |
| `ranges::fold_left`, `ranges::contains` | C++23 | 13 | yes (fold: complete in 23; contains: 19) | yes |
| `flat_map`, `flat_set` | C++23 | 15 | yes (20, 21) | yes (19.51) |
| `mdspan` | C++23 | 16 | yes (18) | yes (19.39) |
| `move_only_function`, `std::generator` | C++23 | 12, 14 | no | yes |
| Heterogeneous `erase` and `extract` | C++23 | 16 | no | yes |
| `inplace_vector`, `function_ref`, `copyable_function` | C++26 draft | 16 | no | no |
| `views::concat` | C++26 draft | 15 | yes (23) | no |
| `span::at` | C++26 draft | yes | yes | no |

Guard code that must build on several libraries with the feature-test macro
(`.claude/skills/cpp-standards/SKILL.md`, section 3).

## Related skills

- `.claude/skills/cpp-standards/SKILL.md`: which standard and which compiler has a feature.
- `.claude/skills/cpp-modern-idioms/SKILL.md`: ownership with smart pointers, move semantics,
  lambdas, error handling idioms.
- `.claude/skills/cpp-coding-standards/SKILL.md`: the C++ Core Guidelines rules by number (SL.con,
  SL.str, ES, Per).
- `.claude/skills/cpp-memory-allocators/SKILL.md`: pools, arenas and allocator measurement for the
  hot path.
- `.claude/skills/cpp-templates-generic-programming/SKILL.md`: the function wrappers and type erasure
  in depth.
