# Algorithms

The families in `<algorithm>` and `<numeric>`: what each needs from its input, what it costs, and
whether it keeps the order of equivalent elements. Complexities are the guarantees stated on the
cppreference page of each algorithm, checked on 2026-11-26; N is the length of the range. The examples
were compiled and run on GCC 16.2, Clang 23.1 (libstdc++ 15 and libc++ 23) and MSVC 19.51.

## Three forms of the same algorithm

| Form | Since | Call | Notes |
|---|---|---|---|
| Iterator pair | C++98 | `std::sort(v.begin(), v.end(), comp)` | works in every standard |
| Constrained | C++20 | `std::ranges::sort(v, comp, proj)` | takes a range or an iterator and a sentinel; takes a projection; checked by concepts; many return more than the classic form (an iterator and the end, or a subrange) |
| Parallel | C++17 | `std::sort(std::execution::par, v.begin(), v.end())` | an execution policy as first argument; see the end of this file |

The `<numeric>` algorithms have no `std::ranges` form in C++20. C++23 adds `std::ranges::fold_left`
and its relatives and `std::ranges::iota`.

## The families

| Family | Algorithms | Precondition | Guarantee |
|---|---|---|---|
| Non-modifying | `find`, `find_if`, `count`, `count_if`, `all_of` / `any_of` / `none_of` (C++11), `for_each`, `for_each_n` (C++17), `equal`, `mismatch`, `search`, `adjacent_find`, `min_element`, `max_element`, `minmax_element` (C++11) | none | linear; `min_element` does exactly max(N-1, 0) comparisons |
| Modifying | `copy`, `copy_if` (C++11), `move`, `transform`, `fill`, `generate`, `replace`, `reverse`, `rotate`, `shuffle` (C++11), `sample` (C++17), `swap_ranges` | the output range is large enough | linear; `rotate` does at most N swaps |
| Removing | `remove`, `remove_if`, `unique` | none | exactly N applications (`unique`: max(0, N-1)); stable; **the container keeps its size** |
| Partitioning | `partition`, `stable_partition`, `is_partitioned` (C++11), `partition_point` (C++11) | `partition_point`: the range is partitioned by the predicate | `partition`: exactly N applications, at most N swaps, not stable. `stable_partition`: exactly N applications, at most N log2(N) swaps, or O(N) with extra memory. `partition_point`: O(log N) applications |
| Sorting | `sort`, `stable_sort`, `partial_sort`, `nth_element`, `is_sorted` (C++11) | random access iterators; a strict weak ordering | `sort`: O(N log N) comparisons, not stable. `stable_sort`: O(N (log N)^2) comparisons, O(N log N) if extra memory is available. `partial_sort`: about N log M comparisons for the first M. `nth_element`: O(N) comparisons **on average** |
| Binary search | `lower_bound`, `upper_bound`, `equal_range`, `binary_search` | the range is partitioned with respect to the value, which a range sorted by the same ordering always is | at most log2(N)+O(1) comparisons (`equal_range`: 2 log2(N)+O(1)); the number of iterator steps is linear unless the iterators are random access |
| Merging and sets | `merge`, `inplace_merge`, `includes`, `set_union`, `set_intersection`, `set_difference`, `set_symmetric_difference` | both inputs sorted by the ordering you pass | `merge`: at most N1+N2-1 comparisons, stable. Set operations: at most 2 (N1+N2)-1 comparisons. `inplace_merge`: N-1 comparisons with extra memory, O(N log N) without |
| Heap | `make_heap`, `push_heap`, `pop_heap`, `sort_heap`, `is_heap` (C++11) | random access; for all but `make_heap`, the range is already a heap by the same ordering | `make_heap`: at most 3N comparisons. `push_heap`: at most log N. `pop_heap`: at most 2 log N. `sort_heap`: at most 2N log N |
| Numeric (`<numeric>`) | `accumulate`, `inner_product`, `partial_sum`, `adjacent_difference`, `iota` (C++11), `reduce`, `transform_reduce`, `inclusive_scan`, `exclusive_scan` (C++17) | see "Folds" | linear |

Notes that apply across the table:

- **Stable** has a defined meaning ([algorithm.stable]): a stable sort keeps the relative order of
  equivalent elements; a stable remove or copy keeps the relative order of the elements that stay; a
  stable merge puts equivalent elements of the first range before those of the second.
- **Violating a precondition is undefined behaviour**, for example a binary search on a range that is
  not partitioned with respect to the value (`algorithm/lower_bound`), or a comparison that is not a
  strict weak ordering ([alg.sorting.general]).
- **`std::sort` needs random access iterators.** `std::list` and `std::forward_list` have member
  `sort`, `merge`, `unique`, `remove` and `reverse`, which relink nodes and keep iterators valid.
- **Algorithms may copy the function objects you pass** ([algorithms.requirements]). A predicate with
  mutable state can therefore be evaluated through different copies; keep the state outside and
  capture it by reference, or wrap the object in `std::ref`.
- **A predicate or comparison must not modify the elements it is given.**
- **`random_shuffle` was removed in C++17.** Use `shuffle` with a `<random>` engine.

## Choosing among the sorting algorithms

| You need | Use |
|---|---|
| Everything in order | `sort`; `stable_sort` when equal elements must keep their order |
| The M smallest, in order | `partial_sort(first, first + M, last)` |
| The element that would be at position k, with smaller ones before it and larger after, in no particular order | `nth_element` (medians, percentiles, "top k" without ordering them) |
| Elements that satisfy a predicate first | `partition` / `stable_partition` |
| Repeated "take the largest" with insertions in between | the heap algorithms or `std::priority_queue` |
| A sorted sequence that stays sorted while you insert | `std::lower_bound` to find the position, or `std::set` / `std::flat_set` |

## Projections (C++20)

A `std::ranges` algorithm takes an optional projection after the comparison or predicate: a callable,
which may be a pointer to member, applied to each element before the comparison sees it. It replaces
most hand-written comparators.

```cpp
// C++20
#include <algorithm>
#include <cassert>
#include <functional>
#include <string>
#include <vector>

struct Order {
    int id;
    std::string customer;
    double total;
};

int main() {
    std::vector<Order> orders{{3, "lee", 40.0}, {1, "kim", 15.0}, {2, "lee", 90.0}, {4, "ada", 15.0}};

    std::ranges::sort(orders, {}, &Order::id);                 // by id, with the default ordering
    assert(orders.front().id == 1);

    std::ranges::stable_sort(orders, {}, &Order::customer);    // equal customers keep their id order
    assert(orders[0].customer == "ada" && orders[2].id == 2 && orders[3].id == 3);

    // The two largest totals, in order, at the front; the rest in unspecified order.
    std::ranges::partial_sort(orders, orders.begin() + 2, std::ranges::greater{}, &Order::total);
    assert(orders[0].total == 90.0 && orders[1].total == 40.0);

    // The element that belongs at index 2 by total, without sorting the rest.
    const auto third = orders.begin() + 2;
    std::ranges::nth_element(orders, third, {}, &Order::total);
    assert(third->total == 40.0);

    // Binary search: the range must be sorted by the same key and ordering.
    std::ranges::sort(orders, {}, &Order::id);
    const auto found = std::ranges::lower_bound(orders, 3, {}, &Order::id);
    assert(found != orders.end() && found->id == 3);
    assert(std::ranges::binary_search(orders, 4, {}, &Order::id));

    // partition returns the second group as a subrange.
    const auto expensive = std::ranges::partition(orders, [](double total) { return total < 20.0; },
                                                  &Order::total);
    assert(expensive.size() == 2);
}
```

## Folds: `accumulate`, `reduce`, `transform_reduce`, `inner_product`

| Algorithm | Since | Order of evaluation | Requirement on the operation |
|---|---|---|---|
| `accumulate(first, last, init, op)` | C++98 | strict left fold: `acc = op(std::move(acc), *it)` for each element in order (the `std::move` since C++20) | none |
| `inner_product(first1, last1, first2, init)` | C++98 | in order | none |
| `reduce(first, last, init, op)` | C++17 | elements may be grouped and rearranged in any order | `op` must be associative and commutative, or the result is non-deterministic |
| `transform_reduce(...)` | C++17 | as `reduce`, after applying a transformation or a pairwise product | as `reduce` |
| `std::ranges::fold_left(range, init, op)` | C++23 | strict left fold | none |

- **The result has the type of `init`.** `accumulate(v.begin(), v.end(), 0)` over `double` elements
  computes in `int`. Write `0.0`, `0LL`, `std::string{}`, as the element type needs.
- **Floating-point addition is not associative**, so `reduce` over `double` may give a different sum
  from `accumulate`, and a different one from run to run under a parallel policy.
- **`reduce` exists for the parallel policies.** Without a policy it still may reorder; use
  `accumulate` when the order matters (string concatenation, subtraction).

```cpp
// C++17
#include <cassert>
#include <functional>
#include <numeric>
#include <string>
#include <vector>

int main() {
    const std::vector<int> quantities{2, 3, 4};
    const std::vector<double> prices{1.5, 2.0, 0.25};

    assert(std::accumulate(quantities.begin(), quantities.end(), 0) == 9);
    assert(std::accumulate(prices.begin(), prices.end(), 0.0) == 3.75);   // 0.0, not 0: the fold is in double

    // A left fold in order: safe for an operation that is not commutative.
    const std::vector<std::string> words{"a", "b", "c"};
    assert(std::accumulate(words.begin(), words.end(), std::string{}) == "abc");

    // reduce may regroup and reorder: only for associative, commutative operations.
    assert(std::reduce(quantities.begin(), quantities.end()) == 9);

    // Sum of pairwise products: in order, or reduce-style.
    assert(std::inner_product(quantities.begin(), quantities.end(), prices.begin(), 0.0) == 10.0);
    assert(std::transform_reduce(quantities.begin(), quantities.end(), prices.begin(), 0.0) == 10.0);

    // Transform each element, then reduce.
    const int squares = std::transform_reduce(quantities.begin(), quantities.end(), 0, std::plus<>{},
                                              [](int quantity) { return quantity * quantity; });
    assert(squares == 29);
}
```

## Sorted-range algorithms, heaps and `unique`

```cpp
// C++11
#include <algorithm>
#include <cassert>
#include <iterator>
#include <vector>

int main() {
    const std::vector<int> a{1, 3, 5, 7};   // both inputs sorted with operator<
    const std::vector<int> b{3, 4, 5};
    std::vector<int> common;
    std::set_intersection(a.begin(), a.end(), b.begin(), b.end(), std::back_inserter(common));
    assert((common == std::vector<int>{3, 5}));
    assert(!std::includes(a.begin(), a.end(), b.begin(), b.end()));

    std::vector<int> heap{4, 1, 9};
    std::make_heap(heap.begin(), heap.end());   // the largest element is at the front
    heap.push_back(12);
    std::push_heap(heap.begin(), heap.end());   // restores the heap after a push_back
    assert(heap.front() == 12);
    std::pop_heap(heap.begin(), heap.end());    // moves the largest to the back; it is not removed
    assert(heap.back() == 12);
    heap.pop_back();
    assert(heap.front() == 9);

    std::vector<int> values{5, 1, 4, 1, 5};
    std::sort(values.begin(), values.end());    // unique only removes adjacent duplicates
    values.erase(std::unique(values.begin(), values.end()), values.end());
    assert((values == std::vector<int>{1, 4, 5}));
}
```

The output of `merge` and the set operations must not overlap either input, and the destination must
have room: write through `std::back_inserter` or size the destination first.

## Execution policies (C++17)

An execution policy as the first argument lets the library run the algorithm differently. It never
makes the code correct; it adds obligations.

| Policy | Since | The library may | You must guarantee |
|---|---|---|---|
| `std::execution::seq` | C++17 | not parallelise; calls are indeterminately sequenced in the calling thread | nothing extra |
| `std::execution::par` | C++17 | run element access functions on several threads | no data races between them: shared state needs synchronisation |
| `std::execution::par_unseq` | C++17 | use several threads and interleave calls within one thread (vectorise) | no data races, and no call of a **vectorization-unsafe** library function: one that synchronizes with another call, such as `mutex::lock` or an atomic operation with acquire or release ordering. The definition exempts memory allocation and deallocation functions (since C++17) and, in the current draft, lock-free atomic read-modify-write operations ([algorithms.parallel.defns]) |
| `std::execution::unseq` | C++20 | interleave calls within the calling thread | as the second half of `par_unseq` |

- If an element access function exits with an exception under any of these policies,
  `std::terminate` is called. If the algorithm needs temporary memory for parallelisation and cannot
  get it, it throws `std::bad_alloc` ([algorithms.parallel.exceptions]).
- The policies are permissions, not orders: an implementation may fall back to sequential execution.
- Function objects passed to a parallel algorithm must not modify objects through their arguments
  and must not rely on the identity of the objects they are given ([algorithms.parallel.user]).
- Whether it helps is a measurement, per algorithm, data size and machine.

Library support, confirmed by compiling the example below on 2026-11-26:

| Library | Status |
|---|---|
| libstdc++ | available since GCC 9. Its manual states that the parallel algorithms depend on Intel TBB 2018 or later and that including `<execution>` requires linking with `-ltbb`. Where the TBB headers are not installed (as on Compiler Explorer), GCC 10 and later select a serial backend (`_PSTL_PAR_BACKEND_SERIAL` is defined) and run `par` sequentially; GCC 9.1 does not compile the example there |
| libc++ 23 | provided only with `-fexperimental-library`; without it the example does not compile. The libc++ documentation lists the parallel algorithms as experimental |
| MSVC | available (since 19.14 per cppreference) |

```cpp
// C++17
#include <algorithm>
#include <cassert>
#include <execution>
#include <functional>
#include <numeric>
#include <vector>

int main() {
    std::vector<long long> values(100000);
    std::iota(values.begin(), values.end(), 1LL);

    // Integer addition is associative and commutative: any grouping gives the same sum.
    const long long sum = std::reduce(std::execution::par, values.begin(), values.end(), 0LL);
    assert(sum == 5000050000LL);

    std::sort(std::execution::par, values.begin(), values.end(), std::greater<>{});
    assert(values.front() == 100000);
}
```

This block was compiled and run on GCC 16.2, on Clang 23.1 with libstdc++ 15, and on MSVC 19.51. With
libc++ 23 it compiles only when `-fexperimental-library` is added.

## Sources

Retrieved 2026-11-25 and 2026-11-26.

- cppreference, under `https://en.cppreference.com/w/cpp/algorithm/`: the index page, `ranges`,
  `sort`, `stable_sort`, `partial_sort`, `nth_element`, `lower_bound`, `binary_search`, `equal_range`,
  `remove`, `unique`, `partition`, `stable_partition`, `partition_point`, `rotate`, `merge`,
  `inplace_merge`, `includes`, `set_union`, `make_heap`, `push_heap`, `pop_heap`, `sort_heap`,
  `min_element`, `accumulate`, `reduce`, `transform_reduce`, `inner_product`, `ranges/sort`,
  `ranges/fold_left`, `execution_policy_tag_t`; and `compiler_support/17`.
- Working draft, `https://eel.is/c++draft/`: `algorithms.requirements`, `algorithm.stable`,
  `alg.sorting.general`, `reduce`, `algorithms.parallel.exec`, `algorithms.parallel.exceptions`,
  `algorithms.parallel.user`.
- `https://gcc.gnu.org/onlinedocs/libstdc++/manual/status.html` (C++17 table, note 3).
- `https://libcxx.llvm.org/UserDocumentation.html` ("Enabling experimental C++ Library features").
