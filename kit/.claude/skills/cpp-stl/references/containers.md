# Containers

Choosing a container, what the standard guarantees about its cost and layout, what it requires of the
element type, the associative interfaces, and erasing. Invalidation has its own file:
`.claude/skills/cpp-stl/references/invalidation.md`.

Facts were checked on 2026-11-25 and 2026-11-26 against cppreference and the working draft (sources at
the end); library support was probed again and the allocation and block-size numbers were measured on
2026-11-30. The examples were compiled and run with GCC 16.2 (libstdc++), Clang 23.1 (libstdc++ 15 and
libc++ 23) and MSVC 19.51, at the standard named in each block's first line.

## Choosing

1. **Start with `std::vector`** (C++ Core Guidelines SL.con.2). It is contiguous, it has the smallest
   per-element overhead, and every algorithm works on it. Leave it only for a guarantee it lacks.
2. **Fixed size known at compile time:** `std::array` (C++11). No allocation; the elements are in the
   object.
3. **Bounded size, no allocation allowed:** `std::inplace_vector` (C++26 draft).
4. **Push and pop at both ends, or pointers that must survive growth at the ends:** `std::deque`.
5. **Pointers, references and iterators that must survive insertion and erasure anywhere, or
   constant-time splicing between sequences:** `std::list`, or `std::forward_list` (C++11) when one
   link per node is enough.
6. **Lookup by key:**
   - sorted iteration, range queries (`lower_bound`), or no usable hash: `std::map` / `std::set`;
   - no ordering needed and a good hash exists: `std::unordered_map` / `std::unordered_set` (C++11);
   - mostly lookups and iteration, few insertions: `std::flat_map` / `std::flat_set` (C++23), or a
     sorted `vector` searched with `std::lower_bound`;
   - duplicate keys: the `multi` variants.
7. **LIFO, FIFO, "largest first":** the adaptors `std::stack`, `std::queue`, `std::priority_queue`.
8. **A parameter that only reads or writes someone else's contiguous elements:** `std::span` (C++20),
   `std::string_view` (C++17), `std::mdspan` (C++23). These are views, not containers.

Complexity decides only for large sizes. Which container is quicker for a given size and element type
is a question for a measurement of an optimised build, not for this table.

### On a hot path

An allocation has no upper bound on its time (`.claude/rules/cpp/hot-path.md`), so count them as well as
comparisons. Measured on 2026-11-30 with a counting global `operator new` on libstdc++ 16 (GCC 16.2),
libc++ 23 (Clang 23.1) and the MSVC STL 19.51, x86-64, `-O2` / `/O2`:

| Operation | libstdc++ 16 | libc++ 23 | MSVC STL 19.51 |
|---|---|---|---|
| 1000 inserts into `map`, or 1000 `push_back` on a `list` | 1000 allocations | 1000 | 1000, plus one when the empty container is constructed |
| 1000 inserts into `unordered_map`, no `reserve` | 1007 (nodes plus bucket arrays) | 1010 | 1005 |
| the same after `reserve(1000)` | 1000 (one per node) | 1000 | 1000 |
| 1000 `push_back` on a `vector`, no `reserve` | 11 reallocations | 11 | 18 |
| the same after `reserve(1000)` | 0 | 0 | 0 |

What follows:

- A node-based container (`map`, `list` and `unordered_map` measured above; `set`, `forward_list`
  and the other associative and unordered containers keep their elements in nodes as well) makes one
  allocation per element, and a traversal follows one pointer per element. On a hot
  path prefer a reserved `vector`, a sorted `vector` or a flat container, or give the node container
  a pool or an arena (`references/allocators-and-pmr.md`, `.claude/skills/cpp-memory-allocators/SKILL.md`).
- `reserve` an unordered container for its peak size before the hot path. A rehash costs time linear
  in the size on average (quadratic in the worst case), all of it inside one insertion: a
  tail-latency spike.
- On the MSVC STL a `deque` of elements larger than 8 bytes allocates one block per element (see the
  block sizes in "Layout"), so it behaves like a node-based container there.
- Prove it in a test with a counting `operator new` (an example is in
  `.claude/skills/cpp-templates-generic-programming/references/type-erasure.md`, section 3), and see
  the cache effect of a traversal with `perf stat -d`.

## Complexity guarantees

What the standard requires. "n" is `size()`. Sources: the container pages on cppreference, and
[sequence.reqmts], [associative.reqmts.general], [unord.req.general] in the draft.

| Container | Index or key access | Insert / erase at the end | At the front | In the middle | Notes |
|---|---|---|---|---|---|
| `array` | `[]` constant | none | none | none | `swap` and move are linear |
| `vector` | `[]` constant | **amortised** constant | linear | linear in the distance to the end | a reallocation is linear in the new size |
| `inplace_vector` (C++26 draft) | `[]` constant | constant | linear | linear in the distance to the end | exceeding `N` throws `std::bad_alloc` |
| `deque` | `[]` constant | constant | constant | linear in the distance to the nearer end | one constructor call per element pushed at an end |
| `list` | none | constant | constant | constant, given an iterator | `splice` of a whole list or one element is constant; of a range from another list, linear |
| `forward_list` | none | no `push_back` | constant | `insert_after` / `erase_after` constant | has no `size()` |
| `set`, `map`, `multi*` | `find`, `contains`, `lower_bound`, `at`, `[]`: logarithmic | n/a | n/a | insert, erase by key: logarithmic. `erase(iterator)`: amortised constant | insertion with a correct hint is amortised constant |
| `unordered_*` | **average** constant, **worst case** linear in n | n/a | n/a | insert, erase: average constant, worst case linear in n | `rehash`, `reserve`: average linear, worst case quadratic |
| `flat_map`, `flat_set` (C++23) | logarithmic | n/a | n/a | insert, erase of one element: linear | they adapt sorted sequence containers |
| `priority_queue` | `top` constant | `push`, `pop`: a logarithmic number of comparisons plus the underlying `push_back` / `pop_back` | n/a | n/a | no iteration |

- `size()` is constant for every standard container that has it ([container.reqmts]).
- The worst case of an unordered container is reached when many keys land in one bucket. That depends
  on the hash function and on the keys, which may come from untrusted input.
- "Amortised constant" for `vector::push_back` means a single call can be linear (a reallocation), and
  any long sequence of calls averages to constant per call. The growth factor is not specified.
- A `set` or `map` member `lower_bound` is logarithmic. `std::lower_bound` on the same container does a
  logarithmic number of comparisons but a linear number of iterator steps, because the iterators are
  not random access (`algorithm/lower_bound`).

## Layout: what is guaranteed

| Fact | Guaranteed by the standard? |
|---|---|
| `array`, `vector<T>` for `T` other than `bool`, `basic_string`, `inplace_vector` are contiguous: `data() + i` is the address of element `i` | Yes |
| `basic_string` is followed by a null terminator: `s.data()[s.size()]` is `CharT()` | Yes, since C++11 |
| `array<T, N>` is an aggregate that holds its `N` elements directly, with no allocation | Yes |
| `vector<bool>` is contiguous or yields `bool&` | No. It is a separate specialization; whether and how it packs bits is implementation-defined |
| `deque` is contiguous | No. It is not |
| `deque` block size | Not specified. Measured on 2026-11-30 with a recording allocator (x86-64, elements of 4 to 1000 bytes): libstdc++ 16 puts `512 / sizeof(T)` elements in a block, at least one (128 four-byte elements; one 300-byte element); libc++ 23 4096 bytes or 16 elements, whichever is larger; the MSVC STL 19.51 16 bytes of elements, so one element per block once an element is larger than 8 bytes |
| `list`, `forward_list`, `set`, `map`, `unordered_*` keep each element at a fixed address for its whole life | Yes: this follows from their invalidation rules and from node handles (C++17) |
| Unordered containers are organised in buckets, and elements with the same hash code are in the same bucket | Yes: `bucket_count`, `bucket`, `load_factor` and local iterators are part of the interface |
| Iteration order of an unordered container | Not specified, and a rehash changes it |
| `vector` growth factor, the capacity after `reserve(n)` beyond "at least n" | Not specified |
| Small-string optimisation, and the size of the inline buffer | Not specified. The standard only allows it (a string's `swap` and move may invalidate iterators) |
| `sizeof` of any container | Not specified |

## The newer sequence and view types

| Type | Standard | What it is | Library support (cppreference support tables, confirmed by compiling) |
|---|---|---|---|
| `std::span<T>`, `std::span<T, N>` | C++20 | A pointer and a length over contiguous elements. Does not own. `operator[]` is unchecked; `at` is C++26 | all three |
| `std::flat_map`, `flat_multimap` | C++23 | Adaptor over two sorted sequences, one of keys and one of values (`vector` by default) | libstdc++ 15, libc++ 20, MSVC 19.51 |
| `std::flat_set`, `flat_multiset` | C++23 | Adaptor over one sorted sequence | libstdc++ 15, libc++ 21, MSVC 19.51 |
| `std::mdspan` | C++23 | Multidimensional view over a flat buffer; row-major (`layout_right`) by default. Does not own | libstdc++ 16, libc++ 18 (partial in 17), MSVC 19.39 |
| `std::inplace_vector<T, N>` | C++26 draft | A `vector` interface over storage inside the object; capacity fixed at `N` | libstdc++ 16; not in libc++ 23 or MSVC 19.51 |

Points that differ from the node-based associative containers:

- A flat container's `value_type` is `pair<Key, T>`, and its `reference` is a pair of references, not
  a reference to a stored pair. The keys and the values live in two separate containers.
- A flat container has no node handles and is not allocator-aware; `extract()` hands back the
  underlying containers and `replace()` puts them back.
- Constructing a flat container from, or calling a member with, `std::sorted_unique` on a range that
  is not sorted or has duplicates is undefined behaviour.
- `inplace_vector` also has `try_push_back` and `try_emplace_back`, which report a full container
  through their return value instead of throwing, and `unchecked_push_back`, whose precondition is
  that there is room. The `try_` functions return `std::optional<reference>` from
  `__cpp_lib_inplace_vector` `202603L` on (libstdc++ 16 reports that value) and a pointer in earlier
  drafts (cppreference `inplace_vector/try_push_back`); code that only tests the result for emptiness
  works with both.

```cpp
// C++23
#include <array>
#include <cassert>
#include <flat_map>
#include <mdspan>
#include <span>
#include <string>
#include <vector>

int sum(std::span<const int> values) {   // accepts any contiguous range of int
    int total = 0;
    for (const int value : values) {
        total += value;
    }
    return total;
}

int main() {
    std::vector<int> dynamic{1, 2, 3};
    std::array<int, 2> fixed{4, 5};
    int raw[] = {6};
    assert(sum(dynamic) + sum(fixed) + sum(raw) == 21);
    assert(sum(std::span{dynamic}.subspan(1)) == 5);

    std::flat_map<std::string, int> ports{{"ssh", 22}, {"http", 80}};
    ports.insert_or_assign("https", 443);
    assert(ports.at("ssh") == 22 && ports.begin()->first == "http");
    assert(ports.keys().size() == 3);    // the sorted keys, in one container

    std::vector<double> cells(6, 0.0);
    std::mdspan grid(cells.data(), 2, 3);    // 2 rows, 3 columns over the same six elements
    grid[1, 2] = 7.0;                        // multidimensional subscript: C++23
    assert(cells[5] == 7.0 && grid.extent(1) == 3);
}
```

```cpp
// C++26
#include <cassert>
#include <inplace_vector>
#include <new>

int main() {
    std::inplace_vector<int, 4> small{1, 2, 3};
    small.push_back(4);
    assert(small.size() == small.capacity());
    bool refused = false;
    try {
        small.push_back(5);                  // no room: throws, nothing is allocated
    } catch (const std::bad_alloc&) {
        refused = true;
    }
    assert(refused && small.size() == 4);
}
```

The first block needs `<mdspan>` and `<flat_map>`: it runs on GCC 16.2, on Clang 23.1 with libc++ and on
MSVC 19.51 (`/std:c++latest`). The second block compiles on GCC 16.2 only (`-std=c++26`): libstdc++ 15,
libc++ 23 and MSVC 19.51 have no `<inplace_vector>`.

## Adaptors

`stack` and `queue` wrap a `deque` by default, `priority_queue` a `vector` with `std::less`, which puts
the **largest** element at `top()`. Pass `std::greater<>` for the smallest. `pop()` returns `void`:
read `top()` or `front()` first. An adaptor has no iterators and no `clear()`.

## What the element type must provide

The requirements are per operation, not per container ([container.alloc.reqmts]):

| Operation | Requirement on `T` |
|---|---|
| `push_back(const T&)`, copy construction of the container | CopyInsertable |
| `push_back(T&&)`, `reserve`, `shrink_to_fit`, `emplace_back` on a `vector` | MoveInsertable |
| `emplace`, `emplace_back`, `try_emplace` | EmplaceConstructible from the arguments |
| `resize(n)` | DefaultInsertable and MoveInsertable |
| `insert` or `erase` in the middle of a `vector` or `deque` | also move-assignable |
| key of `set` / `map` | usable with the comparison object, which must be a strict weak ordering |
| key of `unordered_*` | usable with the hash and the equality predicate; equal keys must hash equal |

A move-only type such as `std::unique_ptr` can be stored in every container; operations that copy do
not compile.

### `vector` reallocation and `noexcept` moves

When a `vector` reallocates, the old elements must reach the new storage. `push_back` and
`emplace_back` give the strong guarantee: if they throw, the vector is unchanged. A throwing move
constructor would break that halfway through, so the rule is ([vector.modifiers], `vector/push_back`):

- if `T`'s move constructor is `noexcept`, or `T` cannot be copied, the elements are moved;
- otherwise they are **copied**, as `std::move_if_noexcept` selects;
- if a non-copyable `T` has a throwing move constructor and it throws, the effects are unspecified.

So a type with an expensive copy and a move constructor that is not `noexcept` is copied at every
reallocation. Declare move operations `noexcept`. Compiler-generated ones are `noexcept` when every
member's are.

```cpp
// C++11
#include <cassert>
#include <vector>

template <bool NoexceptMove>
struct Tracked {
    static int copies;
    static int moves;
    Tracked() = default;
    Tracked(const Tracked&) { ++copies; }
    Tracked(Tracked&&) noexcept(NoexceptMove) { ++moves; }
    Tracked& operator=(const Tracked&) = default;
    Tracked& operator=(Tracked&&) = default;
};
template <bool NoexceptMove> int Tracked<NoexceptMove>::copies = 0;
template <bool NoexceptMove> int Tracked<NoexceptMove>::moves = 0;

template <bool NoexceptMove>
void reallocate_once() {
    std::vector<Tracked<NoexceptMove>> items(4);   // four default-constructed elements
    items.reserve(items.capacity() + 1);           // one reallocation
}

int main() {
    reallocate_once<true>();
    assert(Tracked<true>::moves == 4 && Tracked<true>::copies == 0);
    reallocate_once<false>();
    assert(Tracked<false>::copies == 4 && Tracked<false>::moves == 0);   // copied, not moved
}
```

### Exception guarantees in short

| Operation | Guarantee |
|---|---|
| `vector::push_back`, `emplace_back`, `reserve`, `resize`, `shrink_to_fit` | no effects if an exception is thrown, except by the move constructor of a non-copyable `T` |
| `vector::insert` / `emplace` not at the end | no effects unless the exception comes from a copy or move operation of `T`; for that case the standard promises nothing about the contents |
| `deque::push_back`, `push_front` and the `emplace_` forms | no effects |
| `list`, `forward_list` insertion | no effects |
| a single-element `insert` or `emplace` on an associative or unordered container | no effects (unordered: unless the hash function threw) |
| `erase(iterator)`, `pop_back`, `pop_front`, `clear` | do not throw (for `vector` and `deque`: unless `T`'s assignment throws). `erase(key)` throws only what the comparison, hash or equality throws |
| `swap` | does not throw, unless the swap of the comparison, hash or equality object throws. `array` and `inplace_vector` swap element by element and can throw. With unequal allocators that do not propagate, the behaviour is undefined |

Sources: [container.reqmts] paragraph 66, [vector.modifiers], [vector.capacity], [deque.modifiers],
[associative.reqmts.except], [unord.req.except].

## `emplace_back` or `push_back`

`emplace_back(args...)` constructs the element in place from `args`. `push_back(x)` copies or moves an
existing `T`.

- **It matters** when you have constructor arguments and no object yet: `emplace_back(1, 2)` builds one
  `T`; `push_back(T{1, 2})` builds a temporary and moves it.
- **It does not matter** when you already have the object: `emplace_back(x)` and `push_back(x)` both
  copy, `emplace_back(std::move(x))` and `push_back(std::move(x))` both move.
- **`emplace_back` calls explicit constructors.** `push_back` takes a `T`, so the argument must convert
  implicitly; `emplace_back` performs direct-initialization. A typo that `push_back` would reject
  compiles: `rows.emplace_back(10)` on a `vector<vector<int>>` appends a vector of ten zeros.
- **Never `emplace_back(new T)` into a container of smart pointers.** If the container throws before
  the smart pointer is constructed, the object leaks. Pass `std::make_unique<T>()`.
- `emplace_back` returns a reference to the new element from C++17 on, `void` before.
- For a `map`, `emplace` may build the node, find the key already present and destroy the node again.
  `try_emplace` (C++17) does not touch its arguments when the key exists.

```cpp
// C++17
#include <cassert>
#include <memory>
#include <string>
#include <utility>
#include <vector>

struct Point {
    Point(int x_value, int y_value) : x(x_value), y(y_value) {}
    int x;
    int y;
};

int main() {
    std::vector<Point> points;
    points.emplace_back(1, 2);          // constructed in place from the arguments
    points.push_back(Point{3, 4});      // a temporary, then a move
    points.push_back({5, 6});           // the same; the braces name the constructor

    std::vector<std::string> names;
    std::string name = "ada";
    names.push_back(name);              // a copy; emplace_back(name) does the same
    names.push_back(std::move(name));   // a move; emplace_back(std::move(name)) does the same
    const std::string& last = names.emplace_back(3, 'x');   // string(3, 'x'); returns a reference (C++17)
    assert(last == "xxx");

    std::vector<std::vector<int>> rows;
    rows.emplace_back(10);              // explicit vector(size_type): ten zeros
    // rows.push_back(10);              // does not compile: no implicit conversion from int
    assert(rows.back().size() == 10);

    std::vector<std::unique_ptr<int>> owned;
    owned.push_back(std::make_unique<int>(7));   // owned before the vector can throw
    // owned.emplace_back(new int(7));           // compiles; leaks if growing the vector throws
    assert(points.size() == 3 && names.size() == 3 && *owned.front() == 7);
}
```

## `reserve`, `resize`, `shrink_to_fit`

- `reserve(n)` changes the **capacity**. `size()` is unchanged, and indexing the reserved part is
  undefined behaviour. Use it before a known number of `push_back` calls.
- `resize(n)` changes the **size**: it appends value-initialized elements (zero for arithmetic types)
  or erases from the end. It never reduces the capacity.
- `shrink_to_fit()` is a **non-binding request** to reduce the capacity to the size. The library may
  ignore it. If it reallocates, everything is invalidated.
- `clear()` leaves the capacity of a `vector` unchanged.
- Do not call `reserve(size() + 1)` before every `push_back`: cppreference warns that this can replace
  geometric growth with linear growth and so raise the number of reallocations. To append a range,
  use the range form of `insert` (or `append_range`, C++23).

```cpp
// C++11
#include <cassert>
#include <vector>

int main() {
    std::vector<int> reserved;
    reserved.reserve(100);
    assert(reserved.empty() && reserved.capacity() >= 100);   // no elements yet: reserved[0] is invalid

    std::vector<int> resized;
    resized.resize(100);
    assert(resized.size() == 100 && resized[99] == 0);        // 100 value-initialized elements

    resized.clear();
    assert(resized.empty() && resized.capacity() >= 100);     // clear keeps the storage
    resized.shrink_to_fit();                                  // a request; the capacity may stay
}
```

## Associative containers

| Call | Key absent | Key present | Since |
|---|---|---|---|
| `m[key]` | **inserts** a value-initialized mapped value, returns a reference | returns a reference | always; not available on a `const` map; the mapped type must be default-constructible |
| `m.at(key)` | throws `std::out_of_range` | returns a reference | always (`unordered_map`: C++11) |
| `m.find(key)` | returns `end()` | returns an iterator | always |
| `m.contains(key)` | `false` | `true` | C++20 |
| `m.count(key)` | 0 | 1 (or more for `multi`) | always |
| `m.insert({key, value})`, `m.emplace(key, value)` | inserts | no change; returns the existing element and `false`. The arguments may still have been moved from or a node built and destroyed | `emplace` C++11 |
| `m.try_emplace(key, args...)` | inserts, constructing the mapped value from `args` | no change, and the arguments are not moved from | C++17 |
| `m.insert_or_assign(key, value)` | inserts | assigns the value; `bool` in the result tells which | C++17 |

- Test and use in one lookup: `if (auto it = m.find(k); it != m.end()) use(it->second);` (the
  initializer in `if` is C++17). `contains` followed by `[]` is two lookups.
- `m[key]` in a read path silently grows the map. Use `find` or `at`.
- A map element is `std::pair<const Key, T>`. Writing `for (const std::pair<Key, T>& entry : m)`
  copies every element into a temporary of a different type; write `const auto&`.
- The key of an element is `const`. To change it, `extract` the node (C++17), change `node.key()` and
  insert the node again.

### Heterogeneous lookup

By default `find("text")` on a `map<std::string, T>` builds a temporary `std::string`. With a
**transparent** comparison the lookup compares the argument directly.

| Containers | What enables it | Members | Since |
|---|---|---|---|
| `set`, `map`, `multi*` | the comparison has a member type `is_transparent`; `std::less<>` has | `find`, `count`, `lower_bound`, `upper_bound`, `equal_range` | C++14 |
| the same | | `contains` | C++20 |
| `unordered_*` | **both** the hash and the equality predicate have `is_transparent`; `std::equal_to<>` has, `std::hash` has not, so you write the hash | `find`, `count`, `contains`, `equal_range` | C++20 |
| ordered and unordered | | `erase`, `extract` | C++23 (libstdc++ 16, MSVC 19.32; not in libc++ 23 per cppreference) |
| ordered and unordered | | `at`, `operator[]`, `try_emplace`, `insert_or_assign` and others | C++26 draft (libstdc++ 16 per cppreference) |

The transparent hash must give the same value for every representation of the same key. For strings
the standard guarantees that `std::hash<std::string>` and `std::hash<std::string_view>` agree (C++17).

```cpp
// C++20
#include <cassert>
#include <cstddef>
#include <functional>
#include <map>
#include <memory>
#include <string>
#include <string_view>
#include <unordered_map>
#include <utility>

struct StringHash {
    using is_transparent = void;
    std::size_t operator()(std::string_view text) const noexcept {
        return std::hash<std::string_view>{}(text);
    }
};

int main() {
    using namespace std::string_view_literals;

    std::map<std::string, int, std::less<>> ordered{{"one", 1}};
    assert(ordered.find("one"sv) != ordered.end());   // C++14: no temporary std::string
    assert(ordered.contains("one"sv));                // C++20

    std::unordered_map<std::string, int, StringHash, std::equal_to<>> hashed{{"one", 1}};
    assert(hashed.contains("one"sv));                 // C++20: transparent hash and equality

    const std::map<std::string, int> fixed{{"a", 1}};
    assert(fixed.at("a") == 1);                       // fixed["a"] does not compile on a const map

    assert(ordered.count("missing"sv) == 0);
    (void)ordered["missing"];                         // operator[] inserted {"missing", 0}
    assert(ordered.size() == 2);

    std::map<std::string, std::unique_ptr<int>> owners;
    const bool first_inserted = owners.try_emplace("key", std::make_unique<int>(1)).second;
    auto second = std::make_unique<int>(2);
    const auto [position, inserted] = owners.try_emplace("key", std::move(second));
    assert(first_inserted && !inserted && second != nullptr && *position->second == 1);   // second was not moved from

    const auto [where, was_new] = ordered.insert_or_assign("one", 11);
    assert(!was_new && where->second == 11);
}
```

### Comparators: strict weak ordering

The comparison of a `set`, `map`, `priority_queue`, flat adaptor, and of `sort`, `stable_sort`,
`nth_element`, the heap, merge and set algorithms must be a strict weak ordering ([alg.sorting.general],
cppreference `named_req/Compare`):

- `comp(a, a)` is `false`;
- if `comp(a, b)` and `comp(b, c)` then `comp(a, c)`;
- "neither is less than the other" is transitive too: it defines the equivalence the container uses in
  place of `==`.

A comparison that breaks this makes the behaviour undefined ([res.on.functions]). In practice a sort
may read outside the range or never finish, and a map may lose or duplicate keys. The usual causes:

- `<=` in place of `<` (`comp(a, a)` is `true`);
- comparing two fields with `a.x < b.x || a.y < b.y` (both `comp(a, b)` and `comp(b, a)` can be `true`);
- floating-point keys that can be NaN: every comparison with NaN is `false`, so NaN is "equivalent" to
  every value while those values are not equivalent to each other;
- a comparison that reads state which changes while the container is alive.

Compare several fields with `std::tie` (C++11), or default `operator<=>` (C++20).

```cpp
// C++11
#include <algorithm>
#include <cassert>
#include <string>
#include <tuple>
#include <vector>

struct Employee {
    std::string name;
    int age;
};

bool by_age_then_name(const Employee& a, const Employee& b) {
    return std::tie(a.age, a.name) < std::tie(b.age, b.name);   // lexicographic: a strict weak ordering
}

int main() {
    std::vector<Employee> staff{{"eve", 30}, {"bob", 25}, {"al", 30}};
    std::sort(staff.begin(), staff.end(), by_age_then_name);
    assert(staff[0].name == "bob" && staff[1].name == "al" && staff[2].name == "eve");
}
```

### Hash functions

Requirements on the hash of an unordered container (cppreference `named_req/Hash`, [unord.req.general]):

- the result depends only on the key's value, and is the same for the same value within one run of the
  program. It need not be the same in the next run, so never store or transmit `std::hash` values;
- keys that the equality predicate calls equal must have the same hash;
- it should spread distinct keys evenly. The standard does not say how good `std::hash` is, and gives
  no way to combine hashes.

`std::hash` has no specialization for `std::pair`, `std::tuple` or user types: provide one, or pass a
hash type as the third template argument. Hash exactly the fields that `operator==` compares.

```cpp
// C++11
#include <cassert>
#include <cstddef>
#include <functional>
#include <string>
#include <unordered_set>

struct Endpoint {
    std::string host;
    int port;
    bool operator==(const Endpoint& other) const { return host == other.host && port == other.port; }
};

struct EndpointHash {
    std::size_t operator()(const Endpoint& endpoint) const noexcept {
        const std::size_t first = std::hash<std::string>{}(endpoint.host);
        const std::size_t second = std::hash<int>{}(endpoint.port);
        return first ^ (second + 0x9e3779b9u + (first << 6) + (first >> 2));   // one common way to mix
    }
};

int main() {
    std::unordered_set<Endpoint, EndpointHash> seen;
    seen.insert({"localhost", 80});
    seen.insert({"localhost", 80});
    seen.insert({"localhost", 443});
    assert(seen.size() == 2 && seen.count({"localhost", 443}) == 1);
}
```

## Erasing

| Goal | C++20 and later | Before C++20 |
|---|---|---|
| Remove every element equal to a value from a `vector`, `deque`, `string` | `std::erase(c, value)` | `c.erase(std::remove(c.begin(), c.end(), value), c.end())` |
| Remove every element matching a predicate, sequence container | `std::erase_if(c, pred)` | `c.erase(std::remove_if(c.begin(), c.end(), pred), c.end())` |
| The same for `list`, `forward_list` | `std::erase_if(c, pred)` | `c.remove_if(pred)` (member) |
| The same for `set`, `map`, `unordered_*` | `std::erase_if(c, pred)` | the loop below |
| Remove by key | `c.erase(key)` | `c.erase(key)` |

- **`std::remove` and `std::remove_if` do not erase.** They move the kept elements to the front and
  return the new logical end; the elements behind it are valid but unspecified. Without the following
  `erase` the container keeps its size. Mark the pattern as one statement.
- `std::erase` and `std::erase_if` return the number of elements removed. `std::erase` (by value) does
  not exist for the associative containers; use the member `erase(key)`.
- **Erasing inside a loop:** `erase(iterator)` returns the iterator after the erased element (for the
  associative containers since C++11). Continue from it and do not increment in that iteration. This
  is valid for every container, including the unordered ones, whose `erase` keeps the order of the
  remaining elements.
- **Never erase inside a range-`for`.** `for (auto& x : c)` keeps an iterator to the current element
  and an end iterator, and increments after the body. Erasing the current element invalidates the
  iterator the loop is about to increment; on a `vector` the stored end iterator is invalid too.
  Inserting has the same problem.
- Erasing many elements one at a time from a `vector` is quadratic; `erase_if` is a single pass.

```cpp
// C++20
#include <algorithm>
#include <cassert>
#include <list>
#include <map>
#include <vector>

int main() {
    std::vector<int> values{1, 2, 3, 4, 5, 6};

    const auto removed = std::erase_if(values, [](int value) { return value % 2 == 0; });   // C++20
    assert(removed == 3 && values.size() == 3);

    values.erase(std::remove(values.begin(), values.end(), 3), values.end());   // erase-remove, any standard
    assert((values == std::vector<int>{1, 5}));

    std::map<int, int> scores{{1, 10}, {2, 0}, {3, 30}};
    for (auto it = scores.begin(); it != scores.end();) {   // erase while iterating
        if (it->second == 0) {
            it = scores.erase(it);
        } else {
            ++it;
        }
    }
    assert(scores.size() == 2 && !scores.contains(2));

    std::list<int> nodes{1, 2, 2, 3};
    nodes.remove(2);                                        // list has its own member
    assert(nodes.size() == 2);
}
```

## Thread safety of containers

From the cppreference container overview: `const` member functions of one container may run
concurrently; different elements of one container may be modified concurrently, except elements of
`vector<bool>`; any operation that modifies the container itself (and so may invalidate iterators)
must not run concurrently with anything else on that container. The containers do no locking of their
own.

## Sources

Retrieved 2026-11-25 and 2026-11-26.

- cppreference, under `https://en.cppreference.com/w/cpp/`: `container` and the pages of each
  container named above; `container/vector/push_back`, `emplace_back`, `reserve`, `resize`,
  `shrink_to_fit`, `clear`, `erase2`; `container/map/operator_at`, `at`, `find`, `contains`, `emplace`,
  `try_emplace`, `insert_or_assign`, `erase`, `erase_if`, `extract`; `container/unordered_map/find`,
  `rehash`, `insert`, `erase`; `container/priority_queue/push`, `pop`, `top`; `container/list/splice`;
  `container/flat_map`, `container/flat_set`, `container/mdspan`, `container/span`,
  `container/inplace_vector` and its `try_push_back` page; `named_req/Compare`, `named_req/Hash`;
  `utility/move_if_noexcept`; `string/basic_string`, `string/basic_string/hash`;
  `algorithm/lower_bound`, `algorithm/remove`; `compiler_support/17`, `/20`, `/23`, `/26`.
- Working draft, `https://eel.is/c++draft/`: `container.reqmts`, `container.alloc.reqmts`,
  `sequence.reqmts`, `associative.reqmts.general`, `unord.req.general`, `vector.overview`,
  `vector.capacity`, `vector.modifiers`, `deque.overview`, `deque.modifiers`, `flat.map.overview`,
  `flat.set.overview`, `inplace.vector.overview`, `inplace.vector.modifiers`, `alg.sorting.general`,
  `res.on.functions`.
- C++ Core Guidelines, `https://isocpp.github.io/CppCoreGuidelines/CppCoreGuidelines` (SL.con.2).
- Compiler Explorer, 2026-11-30: a program with a counting global `operator new` and a recording
  allocator, run on GCC 16.2, Clang 23.1 with `-stdlib=libc++` and MSVC 19.51 (allocation counts and
  `deque` block sizes above), and feature-test macro probes for the library rows.
