# Iterator, pointer and reference invalidation

What each container operation does to iterators, pointers and references that already exist. Using an
invalidated one is undefined behaviour: no diagnostic is required, and the program may appear to work.

Every row was checked on 2026-11-25 against the cppreference page named in its last column (all under
`https://en.cppreference.com/w/cpp/container/`) and against the working draft section named in each
heading (`https://eel.is/c++draft/<section>`). Where the two differ, the text says so. The paragraph
numbers cited were re-checked against the draft on 2026-11-30.

## How to read the tables

- **Iterator, pointer, reference** are three separate things. A container may keep an element where it
  is (pointers and references stay valid) and still invalidate every iterator: `deque` growth at an end
  and an unordered rehash both do that.
- **`end()`** does not refer to an element, so the element rules do not cover it. The tables give it
  its own column or say so in the row.
- **"Valid" means "still refers to the same element"**, not "still at the same index". After an erase in
  a `list`, the surviving iterators are valid and their positions have shifted.
- **Nothing is invalidated unless the standard says so.** Calling a member function or passing the
  container to a library function leaves iterators valid and element values unchanged unless that
  function is specified otherwise ([container.reqmts] paragraph 67). Read-only member functions never
  invalidate.

## Summary

| Container | After an insertion | After an erasure |
|---|---|---|
| `array` | no insertion exists | no erasure exists |
| `vector`, `basic_string` | all invalid if the capacity changed; otherwise invalid at and after the insertion point | invalid at and after the first erased element |
| `inplace_vector` (C++26 draft) | never a reallocation; insertion at the end invalidates only `end()` | invalid at and after the first erased element |
| `deque` | iterators: all invalid. Pointers and references: valid if the insertion was at an end, all invalid otherwise | at an end: only the erased elements. In the middle: all invalid |
| `list`, `forward_list` | nothing invalidated | only the erased elements |
| `set`, `map`, `multiset`, `multimap` | nothing invalidated | only the erased elements |
| `unordered_*` | iterators: all invalid if a rehash happened, none otherwise. Pointers and references: never | only the erased elements |
| `flat_map`, `flat_set` and the `multi` forms (C++23) | as the underlying containers (`vector` by default) | as the underlying containers |

Source: `https://en.cppreference.com/w/cpp/container` ("Iterator invalidation"). The flat adaptors and
`inplace_vector` are not in that table; their rows come from [container.adaptors.general] paragraph 5,
[inplace.vector.modifiers] and the cppreference `inplace_vector` page.

## `vector` ([vector.capacity], [vector.modifiers])

A reallocation happens when the new size is greater than the old `capacity()`, when `reserve(n)` is
called with `n > capacity()`, or when `shrink_to_fit()` decides to reallocate. After `reserve(n)`, no
insertion reallocates until one would make `size()` greater than `capacity()`.

| Operation | Iterators, pointers, references to elements | `end()` | cppreference page |
|---|---|---|---|
| `push_back`, `emplace_back` (C++11), `append_range` (C++23) | reallocation: all invalid. No reallocation: all valid | invalid | `vector/push_back`, `vector/emplace_back` |
| `insert`, `emplace` (C++11), `insert_range` (C++23) | reallocation: all invalid. No reallocation: valid before the insertion point, invalid at and after it | invalid | `vector/insert`, `vector/emplace` |
| `erase` | valid before the first erased element, invalid at and after it | invalid | `vector/erase` |
| `pop_back` | only the erased element invalid | invalid | `vector/pop_back` |
| `resize` to a smaller size | only the erased elements invalid; the capacity is not reduced | invalid | `vector/resize`, `vector` (table) |
| `resize` to a larger size | capacity changed: all invalid. Otherwise: all valid | invalid | `vector` (table) |
| `reserve(n)` | `n > capacity()`: all invalid. Otherwise: all valid | invalid only if it reallocated | `vector/reserve` |
| `shrink_to_fit` (C++11) | reallocation: all invalid. No reallocation: all valid | invalid only if it reallocated | `vector/shrink_to_fit` |
| `clear` | all invalid; `capacity()` is unchanged | invalid | `vector/clear` |
| `assign`, `assign_range` (C++23), `operator=` | all invalid (for move assignment see below) | invalid | `vector` (table), [sequence.reqmts] |
| `swap`, `std::swap` | all valid; they refer to the same elements, which now belong to the other vector | invalid | `vector/swap`, [container.reqmts] |
| move constructor | all valid; they refer to the same elements, now in the new vector | not covered | `vector/vector` (notes) |
| move `operator=` | as the move constructor for iterators into the source, unless unequal allocators that do not propagate force element-wise moves: then all invalid | not covered | `vector/operator=` (notes) |

Notes:

- The draft words the `swap` row as "it is unspecified whether an iterator with value `a.end()` before
  the swap will have value `b.end()` after", and adds that `end()` "can be invalidated". Treat it as
  invalid.
- The two move rows follow from the general rule in [container.reqmts] paragraph 67, as cppreference
  explains on those pages. The direct wording proposed in LWG issue 2321 was still open on 2026-11-25,
  so do not rely on `end()` of the source.
- `vector<bool>` is a separate specialization. It need not store its elements contiguously, and its
  `operator[]` returns a proxy object by value, not a `bool&`, so there are no element pointers or
  references to keep valid (`vector_bool`).

## `deque` ([deque.modifiers], [deque.capacity])

| Operation | Iterators | Pointers and references | `end()` | cppreference page |
|---|---|---|---|---|
| `push_front`, `push_back`, `emplace_front`, `emplace_back` (C++11), `prepend_range`, `append_range` (C++23), `insert`/`emplace` at `begin()` or `end()` | all invalid | all valid | invalid | `deque/push_back`, `deque/push_front`, `deque/insert` |
| `insert`, `emplace`, `insert_range` (C++23) in the middle | all invalid | all invalid | invalid | `deque/insert` |
| `pop_front`, `erase` at the beginning that leaves the last element | only the erased elements | only the erased elements | valid | `deque/pop_front`, `deque/erase` |
| `pop_back`, `erase` that removes the last element | only the erased elements | only the erased elements | invalid | `deque/pop_back`, `deque/erase` |
| `erase` that removes neither the first nor the last element | all invalid | all invalid | invalid | `deque/erase` |
| `resize` to a smaller size | only the erased elements | only the erased elements | invalid | `deque` (table and notes) |
| `resize` to a larger size | all invalid | all valid | invalid | `deque` (table and notes) |
| `shrink_to_fit` (C++11) | all invalid | all invalid | invalid | `deque/shrink_to_fit` |
| `clear`, `assign`, `assign_range` (C++23), `operator=` | all invalid | all invalid | invalid | `deque/clear`, `deque` (table), [sequence.reqmts] |
| `swap`, `std::swap` | all valid, now in the other deque | all valid | invalid | `deque/swap` |
| move constructor, move `operator=` | as `vector` | as `vector` | not covered | `deque/deque`, `deque/operator=` |

The draft makes `shrink_to_fit` a non-binding request that has no effect when the size equals "the old
capacity". A `deque` has no `capacity()` to check, so assume everything is invalid after the call, as
the cppreference page states.

The row to remember: **pushing at an end of a `deque` invalidates every iterator and keeps every
pointer and reference.** Keep a pointer or an index to a `deque` element across a push, never an
iterator.

## `list` and `forward_list` ([list.modifiers], [list.ops], [forward.list.modifiers], [forward.list.ops])

| Operation | Iterators, pointers, references | `end()` | cppreference page |
|---|---|---|---|
| `insert`, `emplace`, `push_front`, `push_back`, `emplace_front`, `emplace_back`, the `_range` forms (C++23); `forward_list`: `insert_after`, `emplace_after`, `push_front` | all valid | valid | `list/insert`, `forward_list/insert_after` |
| `erase`, `pop_front`, `pop_back`, `remove`, `remove_if`, `unique`; `forward_list`: `erase_after` | only the erased elements | valid | `list/erase`, [list.ops], [forward.list.modifiers] |
| `resize` | only the erased elements, if any | valid | [list.modifiers], [forward.list.modifiers] |
| `splice` (`list`), `splice_after` (`forward_list`), `merge` | all valid; those to the moved elements now belong to the destination list | valid | `list/splice`, `list/merge`, `forward_list/splice_after` |
| `sort`, `reverse` | all valid; each still refers to its element, whose position changed | valid | `list/sort`, [list.ops] |
| `clear` | all invalid | cppreference says it stays valid; the draft's general rule for `clear` ([sequence.reqmts] paragraph 54) says it may be invalidated, so do not rely on it | `list/clear`, `forward_list/clear` |
| `assign`, `assign_range` (C++23) | all invalid | not specified | [sequence.reqmts] |
| `swap`, `std::swap` | all valid, now in the other list | unspecified which list it belongs to afterwards | `list/swap` |

`splice` between lists whose allocators compare unequal is undefined behaviour ([list.ops] paragraph 2).

## `set`, `map`, `multiset`, `multimap` ([associative.reqmts.general] paragraphs 175 and 176)

| Operation | Iterators, pointers, references | `end()` | cppreference page |
|---|---|---|---|
| `insert`, `emplace`, `emplace_hint` (C++11), `insert_range` (C++23), `map::operator[]`, `try_emplace`, `insert_or_assign` (C++17) | all valid | valid | `map/insert`, `map/emplace`, `map/emplace_hint`, `map/operator_at`, `map/try_emplace`, `map/insert_or_assign` |
| `erase` | only the erased elements | valid | `map/erase` |
| `extract` (C++17) | iterators to the extracted element are invalid. Pointers and references to it stay valid, but using them while the node handle owns the element is undefined | valid | `map/extract` |
| `insert(node_handle)` (C++17) | all valid. Pointers and references obtained through the node handle become invalid; those obtained before the `extract` are usable again | valid | `map/insert` |
| `merge` (C++17) | all valid; pointers and references to transferred elements now refer into the destination | valid | `map/merge` |
| `clear` | all invalid | valid | `map/clear` |
| `swap`, `std::swap` | all valid, now in the other container | invalid | `map/swap`, [container.reqmts] |

For `merge`, the draft guarantees that iterators to transferred elements keep working as iterators into
the destination only when both containers have the same iterator type.

## `unordered_set`, `unordered_map` and the `multi` forms ([unord.req.general] paragraphs 9 and 242 to 244)

A rehash invalidates all iterators. It never invalidates pointers or references to elements. An
insertion of `n` elements does not affect iterators when
`size() + n <= max_load_factor() * bucket_count()`.

| Operation | Iterators | Pointers and references | cppreference page |
|---|---|---|---|
| `insert`, `emplace`, `emplace_hint`, `insert_range` (C++23), `unordered_map::operator[]`, `try_emplace`, `insert_or_assign` (C++17) | rehash: all invalid. No rehash: all valid | all valid | `unordered_map/insert`, `unordered_map/emplace`, `unordered_map/operator_at`, `unordered_map/try_emplace` |
| `rehash`, `reserve` | all invalid | all valid | `unordered_map` (table), [unord.req.general] |
| `erase` | only the erased elements; the relative order of the others is kept | only the erased elements | `unordered_map/erase` |
| `extract` (C++17) | only those to the extracted element; the relative order of the others is kept | stay valid, unusable while the node handle owns the element | `unordered_map/extract` |
| `insert(node_handle)` (C++17) | rehash: all invalid. No rehash: all valid | as `map` | `unordered_map/insert` |
| `merge` (C++17) | invalid: all iterators into the destination and all iterators to transferred elements. Valid: iterators to elements left in the source | all valid; transferred elements now belong to the destination | `unordered_map/merge` |
| `clear`, `operator=` | all invalid; `end()` may be invalidated too | all invalid | `unordered_map/clear`, `unordered_map` (table) |
| `swap`, `std::swap` | all valid, now in the other container; `end()` is invalidated | all valid | `unordered_map/swap` |

`unordered_map::operator[]` is an insertion when the key is absent, so it can rehash.

## `array`

Iterators, pointers and references to elements stay valid for the whole lifetime of the array. `swap`
and `fill` change the values of the elements; an iterator keeps referring to the same element of the
same array and therefore sees the new value. `array::swap` is linear and swaps element by element, so
it does not carry iterators over to the other array as the `swap` of the other containers does
(`array`, `array/swap`, [array.members]).

## `basic_string` ([string.require] paragraph 4)

Iterators, pointers and references into a string may be invalidated by:

- any non-`const` member function **except** `operator[]`, `at`, `data`, `front`, `back`, `begin`,
  `rbegin`, `end` and `rend`;
- passing the string to a standard library function that takes it by reference to non-`const`
  (`std::swap`, `operator>>`, `std::getline`).

Two differences from `vector` follow:

- `swap` may invalidate all iterators and references (`string/basic_string/swap`).
- Move assignment may invalidate iterators, pointers and references to the elements of the source
  (`string/basic_string/operator=`).

The pointer returned by `data()` or `c_str()` follows the same rule.

## Views: `span`, `string_view`, `mdspan`

A view owns nothing. For a `span s`, pointers, iterators and references to its elements are invalidated
when an operation invalidates a pointer in `[s.data(), s.data() + s.size())` (`span`). A `span` or
`string_view` over a `vector` or `string` is dead after the next reallocation of that owner.

## Adaptors

- `stack`, `queue` and `priority_queue` have no iterators. The reference returned by `top()`,
  `front()` or `back()` is a reference into the underlying container and follows its rules
  (`deque` by default for `stack` and `queue`, `vector` for `priority_queue`). `priority_queue::push`
  and `pop` also rearrange the elements, so do not keep a reference from `top()` across them.
- `flat_map`, `flat_set`, `flat_multimap`, `flat_multiset` (C++23): `insert`, `emplace` and `erase`
  affect iterators, pointers and references exactly as the same member of the underlying container
  does ([container.adaptors.general] paragraph 5). With the default `vector`, an insertion can
  reallocate, and an insertion or erasure shifts every element after it. The position depends on the
  key, so treat every iterator and reference as invalid after any insertion or erasure. cppreference
  marks its own invalidation section for the flat adaptors as incomplete.

## `inplace_vector` (C++26 draft; [inplace.vector.modifiers], cppreference `inplace_vector`)

The elements live inside the object, so there is never a reallocation and `capacity()` is always `N`.

| Operation | Iterators, pointers, references | `end()` |
|---|---|---|
| `push_back`, `emplace_back`, `try_push_back`, `try_emplace_back`, `unchecked_push_back`, `unchecked_emplace_back`, `append_range` | all valid | invalid if an element was inserted |
| `insert`, `emplace`, `insert_range` | may be invalidated | invalid |
| `erase`, `pop_back` | invalid at and after the first erased element | invalid |
| `clear`, `assign`, `assign_range`, `operator=`, `resize` | may be invalidated | invalid |
| `swap`, moving the whole `inplace_vector` | all iterators invalid | invalid |

`swap` and move are the difference from `vector`: they work element by element in linear time, and an
iterator keeps pointing at the same slot of the same object.

## Node handles (C++17; [container.node], cppreference `node_handle`)

`extract` removes an element from a `set`, `map` or unordered container without destroying it and
returns a node handle that owns it. `insert(std::move(handle))` puts it into a container with
compatible nodes, and `merge` does this for every element that fits. No element is copied or moved;
only the links between nodes change.

- Extraction invalidates the iterators to that element and nothing else.
- While the handle owns the element, do not touch the element through old pointers or references.
- A handle lets you change the key of a map element without reallocating it: `handle.key()` is a
  non-`const` reference.
- A handle that still owns an element when it is destroyed destroys and deallocates the element.
- `insert` of a handle into a unique-key container that already has the key fails: `inserted` is
  `false` and the returned `node` member holds the element.
- `merge` leaves in the source every element whose key is already in a unique-key destination.
- Inserting a handle into a container whose allocator differs from the handle's is undefined.

## A demonstration of the guarantees

Each assertion states a guarantee from the tables. The program has no undefined behaviour.

```cpp
// C++17
#include <cassert>
#include <deque>
#include <iterator>
#include <list>
#include <map>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>

int main() {
    // vector: no reallocation while size() stays within the reserved capacity.
    std::vector<int> numbers;
    numbers.reserve(8);
    numbers.push_back(1);
    const int* first = &numbers.front();
    for (int i = 2; i <= 8; ++i) {
        numbers.push_back(i);
    }
    assert(first == &numbers.front());

    // deque: growth at either end keeps pointers and references (iterators are gone).
    std::deque<int> queue{1, 2, 3};
    const int& middle = queue[1];
    for (int i = 0; i < 1000; ++i) {
        queue.push_back(i);
        queue.push_front(i);
    }
    assert(middle == 2 && &middle == &queue[1001]);

    // unordered_map: a rehash keeps pointers and references (iterators are gone).
    std::unordered_map<int, std::string> names{{1, "one"}};
    const std::string* one = &names.at(1);
    names.rehash(4096);
    for (int i = 2; i < 1000; ++i) {
        names.emplace(i, "x");
    }
    assert(one == &names.at(1) && *one == "one");

    // list: splice relinks nodes; the iterator follows its element into the other list.
    std::list<int> left{1, 2, 3};
    std::list<int> right{10};
    const auto two = std::next(left.begin());
    right.splice(right.end(), left, two);
    assert(*two == 2 && std::next(right.begin()) == two && left.size() == 2);

    // swap: iterators keep their elements, which now belong to the other container.
    std::vector<int> a{1, 2, 3};
    std::vector<int> b{9};
    const auto it = a.begin();
    a.swap(b);
    assert(it == b.begin() && *it == 1);

    // map: extract a node, change its key, insert it again. The element never moves.
    std::map<std::string, int> ages{{"ana", 30}};
    const int* age = &ages.at("ana");
    auto node = ages.extract("ana");
    node.key() = "anna";
    const auto placed = ages.insert(std::move(node));   // fails if the key exists: check the result
    assert(placed.inserted && age == &ages.at("anna") && *age == 30);
}
```

## Working rules

- **Re-acquire after a mutation.** After any call that can invalidate, take iterators, pointers,
  references, spans and string views again. Use the iterator that `insert` and `erase` return.
- **Hold an index or a key, not an iterator**, when a `vector` or `deque` can grow between uses.
- **`reserve` first** when pointers into a `vector` must survive a known number of insertions.
- **Choose the container for the guarantee you need.** Addresses that survive insertion: `list`,
  `forward_list`, `set`, `map`, the unordered containers, or a `deque` that only grows at its ends.
- **Never insert into or erase from a container inside a range-`for` over it.** The loop holds
  iterators that the call may invalidate (`.claude/skills/cpp-stl/references/containers.md`, "Erasing").
- **Aliasing arguments.** The arguments of `emplace` may refer to an element of the same container
  ([sequence.reqmts], note on `emplace`). `assign(n, value)` requires that `value` is not a reference
  into the container, and the iterators given to `insert(pos, first, last)` and `assign(first, last)`
  must not be iterators into it.

## Sources

Retrieved 2026-11-25.

- cppreference, under `https://en.cppreference.com/w/cpp/container/`: the overview page itself and
  `array`, `array/swap`, `vector`, `vector_bool`, `vector/vector`, `vector/operator=`,
  `vector/push_back`, `vector/emplace_back`, `vector/insert`, `vector/emplace`, `vector/erase`,
  `vector/pop_back`, `vector/resize`, `vector/reserve`, `vector/shrink_to_fit`, `vector/clear`,
  `vector/swap`; `deque` and its `deque`, `operator=`, `insert`, `erase`, `push_back`, `push_front`,
  `pop_back`, `pop_front`, `resize`, `shrink_to_fit`, `clear`, `swap` pages; `list/insert`,
  `list/erase`, `list/splice`, `list/merge`, `list/sort`, `list/swap`, `list/clear`;
  `forward_list/insert_after`, `forward_list/erase_after`, `forward_list/splice_after`,
  `forward_list/clear`; `map` and its `insert`, `emplace`, `emplace_hint`, `operator_at`,
  `try_emplace`, `insert_or_assign`, `erase`, `extract`, `merge`, `swap`, `clear` pages;
  `unordered_map` and its `unordered_map`, `insert`, `emplace`, `operator_at`, `try_emplace`, `erase`,
  `extract`, `merge`, `rehash`, `reserve`, `swap`, `clear` pages; `node_handle`, `span`, `flat_map`,
  `flat_set`; `inplace_vector` and its `push_back`, `try_push_back`, `insert`, `erase`, `swap` pages.
- cppreference, under `https://en.cppreference.com/w/cpp/string/basic_string/`: `swap`, `operator=`,
  `reserve`, `shrink_to_fit`, `data`, `c_str`.
- Working draft, `https://eel.is/c++draft/`: `container.reqmts`, `container.alloc.reqmts`,
  `sequence.reqmts`, `vector.capacity`, `vector.modifiers`, `deque.capacity`, `deque.modifiers`,
  `list.modifiers`, `list.ops`, `forward.list.modifiers`, `forward.list.ops`, `array.members`,
  `associative.reqmts.general`, `unord.req.general`, `container.node`, `string.require`,
  `container.adaptors.general`, `flat.map.overview`, `flat.set.overview`, `inplace.vector.overview`,
  `inplace.vector.modifiers`.
- `https://cplusplus.github.io/LWG/issue2321` (status Open, last modified 2023-01-20).
