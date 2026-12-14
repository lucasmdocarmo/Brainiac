# Ranges and views (C++20, C++23)

What a view is, how long it is valid, which views remember state, and how to get a container back.
Checked against cppreference and the working draft on 2026-11-26. The examples were compiled and run on
GCC 16.2, Clang 23.1 (libstdc++ 15 and libc++ 23) and MSVC 19.51.

## The model

- A **range** is anything with `ranges::begin` and `ranges::end`. The two may have different types:
  the end is a **sentinel**. A range whose `begin` and `end` have the same type is a **common range**.
- A **range algorithm** (`std::ranges::sort`, `find`, ...) runs at once on the whole range.
- A **view** is a range that is cheap to move, and cheap to copy when it can be copied at all
  (`ranges/view`). A **range adaptor** (`std::views::filter`, `transform`, ...) builds a view from a
  range. Adaptors compose with `|`, and their work happens only while the resulting view is iterated.
- `begin()` and `end()` of every range must run in amortised constant time (`ranges/range`). That
  requirement is why some views cache; see below.

## Who owns the elements

Adapting a range first passes it through `views::all` (`ranges/all_view`):

| What you pipe in | What the view holds | Lifetime |
|---|---|---|
| a view | a copy or a move of that view | as that view |
| an lvalue container | `ref_view`: a pointer to the container | **the container must outlive the view** |
| an rvalue container | `owning_view`: the container, moved in | the view owns it (P2415R2, applied to C++20 as a defect report) |

So `make_vector() | views::filter(p)` is safe to keep, and `local | views::filter(p)` must not leave
the scope of `local`. A view over an lvalue also inherits every invalidation rule of the container:
a `push_back` that reallocates kills it.

## Borrowed ranges and `ranges::dangling`

An algorithm that returns an iterator into its argument cannot return one into a temporary that is
about to be destroyed. When the argument is an rvalue range that is not a **borrowed range**, the
return type becomes `std::ranges::dangling`, an empty placeholder: the call compiles, and the first
use of the result as an iterator does not (`ranges/dangling`).

A borrowed range is one whose iterators stay valid after the range object is gone
(`ranges/borrowed_range`): any lvalue, and `std::string_view`, `std::span`, `ranges::subrange`,
`ranges::ref_view`, `ranges::empty_view`, `ranges::iota_view`. Several adaptors are borrowed when
their underlying view is (`take`, `drop`, `common`, `reverse` and others); `filter` and `transform`
never are, because their iterators point back into the view.

## Views that cache, and what follows

To keep `begin()` amortised constant, a view whose first element takes a search stores the result of
the first `begin()` call inside the view object:

| View | Caches | Source |
|---|---|---|
| `filter_view` | the first matching element, when the underlying range is a forward range | `ranges/filter_view` |
| `drop_while_view` | the first element not dropped | `ranges/drop_while_view` |
| `chunk_by_view` (C++23) | the end of the first chunk | `ranges/chunk_by_view` |
| `split_view` | the first match of the pattern | `ranges/split_view` |
| `drop_view` | `begin()`, unless the underlying range is random access and sized | `ranges/drop_view` |
| `reverse_view` | `begin()`, unless the underlying range is a common range | `ranges/reverse_view` |
| `slide_view` (C++23) | `begin()` or `end()` for some underlying ranges | `ranges/slide_view` |

Consequences:

1. **`begin()` modifies the view, so these views have no `const` `begin()`** in the caching cases. A
   function taking `const auto& view` cannot iterate a `filter` view. Take views by value (they are
   cheap to copy) or by forwarding reference.
2. **Do not change the underlying range between traversals.** The cache is not refreshed. cppreference
   says of `drop_while_view` and `chunk_by_view` that later uses "might have unintuitive behavior".
   Build the view where you use it instead of storing it.
3. **Do not modify an element through a `filter` view so that it no longer satisfies the predicate.**
   The draft notes that this can result in undefined behaviour when the underlying range is a forward
   range ([range.filter.iterator]).
4. **Using a view from several threads is not read-only**, even when you only iterate: the first
   `begin()` writes the cache.

## `views::common` and building containers

The iterator-pair constructors and classic algorithms need both iterators to have the same type. A
view such as `iota(1) | take_while(p)` has a sentinel of another type, so
`std::vector<int> v(view.begin(), view.end())` does not compile.

| Standard | Do this |
|---|---|
| C++20 | `auto c = view \| std::views::common;` then `std::vector<int> v(c.begin(), c.end());`, or `std::ranges::copy(view, std::back_inserter(v))` |
| C++23 | `auto v = view \| std::ranges::to<std::vector>();`, or `std::vector<int> v(std::from_range, view);`, or `v.append_range(view)` |

`std::ranges::to` (C++23) deduces the element type when given a template name
(`to<std::vector>()`), converts to an explicit type (`to<std::vector<long>>()`), reserves when the
range is sized and the container can reserve, and works for nested ranges (`ranges/to`).

## Example: laziness, ownership, dangling, const, common

```cpp
// C++20
#include <algorithm>
#include <cassert>
#include <concepts>
#include <iterator>
#include <ranges>
#include <span>
#include <vector>

std::vector<int> make_values() { return {5, 3, 8}; }

int main() {
    const std::vector<int> values{1, 2, 3, 4, 5, 6};

    // Lazy: building the pipeline calls nothing.
    int calls = 0;
    auto squares = values | std::views::transform([&calls](int value) { ++calls; return value * value; });
    auto even_squares = squares | std::views::filter([](int value) { return value % 2 == 0; });
    assert(calls == 0);

    std::vector<int> first_two;
    std::ranges::copy(even_squares | std::views::take(2), std::back_inserter(first_two));
    assert((first_two == std::vector<int>{4, 16}) && calls > 0);

    // const iteration: transform over a const-iterable range has it, filter over a forward range has not.
    static_assert(std::ranges::range<const decltype(squares)>);
    static_assert(!std::ranges::range<const decltype(even_squares)>);

    // An rvalue container that is not a borrowed range: the result type is ranges::dangling.
    static_assert(std::same_as<decltype(std::ranges::max_element(make_values())), std::ranges::dangling>);

    // A borrowed range may be a temporary: span does not own, so the iterator outlives it.
    static int table[] = {5, 3, 8};
    const auto best = std::ranges::max_element(std::span{table});
    assert(*best == 8);

    // An rvalue container piped into an adaptor is moved into the view.
    auto owned = make_values() | std::views::drop(1);
    assert(std::ranges::distance(owned) == 2);

    // iota | take_while has a sentinel: not a common range, so no iterator-pair constructor.
    auto small = std::views::iota(1) | std::views::take_while([](int value) { return value < 4; });
    static_assert(!std::ranges::common_range<decltype(small)>);
    auto common = small | std::views::common;
    const std::vector<int> collected(common.begin(), common.end());
    assert((collected == std::vector<int>{1, 2, 3}));
}
```

## The C++23 additions

| Addition | What it does | libstdc++ | libc++ | MSVC |
|---|---|---|---|---|
| `ranges::to` | collect a range into a container | 14 (the containers' `from_range` constructors: 15) | 17 | 19.34 |
| `views::zip`, `zip_transform`, `adjacent`, `pairwise`, `adjacent_transform` | iterate several ranges together; sliding tuples of N | 13 | 22 (partial from 15) | 19.37 |
| `views::enumerate` | pairs of index and element; the index type is the range's difference type | 13 | 23 | 19.37 |
| `views::chunk`, `views::slide` | consecutive groups of N; sliding windows of N | 13 | not in libc++ 23 | 19.33 |
| `views::chunk_by` | split where a binary predicate fails between neighbours | 13 | 18 | 19.33 |
| `views::join_with` | flatten with a separator | 13 | 21 | 19.34 |
| `views::stride` | every Nth element | 13 | 23 | 19.34 |
| `views::repeat` | a value repeated, bounded or not | 13 | 17 | 19.36 |
| `views::cartesian_product` | all combinations | 13 | not in libc++ 23 | 19.37 |
| `views::as_rvalue` | elements as rvalues, to move out of a range | 13 | 16 | 19.34 |
| `views::as_const` | elements as const | 13 | not in libc++ 23 | 19.36 |
| `ranges::fold_left` and relatives, `ranges::contains`, `starts_with`, `ends_with` | algorithms | 13, 13, 16 | 23, 19, 18 | 19.35, 19.34, 19.31 |
| `std::generator` | a coroutine that is an input range | 14 | not in libc++ 23 | 19.43 |
| `ranges::range_adaptor_closure` | base class to make your own adaptor work with `\|` | 13 | 19 | 19.34 |
| `views::concat` (C++26 draft) | several ranges end to end | 15 | 23 | not in MSVC 19.51 |

Versions are from the cppreference support tables (`compiler_support/23`, `compiler_support/26`). The
"not in" entries were confirmed by compiling on 2026-11-26. On 2026-11-30 the libstdc++ and libc++
cells were probed again on Compiler Explorer (feature-test macros on GCC 13 to 16 and libc++ 21 to 23,
plus compiles): `ranges::to` is defined from GCC 14 and a `range_adaptor_closure` adaptor compiles on
GCC 13.1 and fails on 12.4, and on libc++ 19 but not 18.

In C++23 the temporaries in the range initializer of a range-`for` live until the loop ends; before
C++23, `for (auto& x : make().items())` destroys the result of `make()` before the first iteration.
Compiler support for that change is listed in `.claude/skills/cpp-standards/references/cpp23.md`.

```cpp
// C++23
#include <cassert>
#include <cstddef>
#include <map>
#include <ranges>
#include <string>
#include <vector>

int main() {
    const std::vector<std::string> names{"ada", "bob", "cy"};
    const std::vector<int> ids{1, 2, 3};

    const auto lengths = names
                       | std::views::transform([](const std::string& name) { return name.size(); })
                       | std::ranges::to<std::vector>();
    assert((lengths == std::vector<std::size_t>{3, 3, 2}));

    for (const auto [index, name] : std::views::enumerate(names)) {
        assert(names[static_cast<std::size_t>(index)] == name);
    }

    std::map<int, std::string> by_id;
    for (const auto& [id, name] : std::views::zip(ids, names)) {
        by_id.emplace(id, name);
    }
    assert(by_id.at(2) == "bob");

    const std::vector<int> from_view(std::from_range, std::views::iota(0, 4));
    assert(from_view.size() == 4);

    const auto joined = names | std::views::join_with(',') | std::ranges::to<std::string>();
    assert(joined == "ada,bob,cy");

    const auto every_other = std::views::iota(0, 7) | std::views::stride(2) | std::ranges::to<std::vector>();
    assert((every_other == std::vector<int>{0, 2, 4, 6}));
}
```

## Working rules

- Build a pipeline where it is consumed. A view stored in a member or returned from a function needs
  a reason and a lifetime argument.
- Return a container, not a view of a local. Return a view only over data the caller owns (a
  parameter passed by reference, a member of an object that outlives the result).
- Constrain a function that accepts any view with a range concept and take it by value or by
  forwarding reference: `void f(std::ranges::input_range auto&& range)`.
- An input-only view (one over `std::istream`, a `std::generator`) can be traversed once.
- A long pipeline is evaluated element by element through every stage, and `filter` after
  `transform` calls the transformation again when the element is dereferenced after the test. Do not
  put side effects or expensive work in a `transform` that feeds a `filter` without measuring;
  `views::cache_latest` addresses this in the C++26 draft.
- Views do not check bounds or lifetimes. The library's hardening and debug modes, and
  AddressSanitizer, are how such bugs are found; which of them a build uses is the repo's decision.

## Sources

Retrieved 2026-11-26.

- cppreference, under `https://en.cppreference.com/w/cpp/ranges/`: the index page, `range`, `view`,
  `viewable_range`, `borrowed_range`, `dangling`, `borrowed_iterator_t`, `all_view`, `ref_view`,
  `owning_view`, `filter_view`, `drop_while_view`, `drop_view`, `reverse_view`, `chunk_by_view`,
  `slide_view`, `split_view`, `common_view`, `to`, `enumerate_view`, `zip_view`, `join_with_view`,
  `stride_view`, `range_adaptor_closure`; `https://en.cppreference.com/w/cpp/container/vector/vector`
  (the `from_range` constructor); `compiler_support/23`, `compiler_support/26`.
- Working draft, `https://eel.is/c++draft/`: `range.range`, `range.view`, `range.dangling`,
  `range.filter.view`, `range.filter.iterator`, `range.drop.while.view`, `range.drop.view`,
  `range.reverse.view`, `range.utility.conv.to`.
