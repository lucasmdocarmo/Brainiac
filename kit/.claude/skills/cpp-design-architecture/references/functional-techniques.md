# Functional techniques and what they cost

Pure functions, immutable data, composition of fallible steps and lazy pipelines make code easier
to test, replay and run in parallel. Each also has a cost that functional languages hide behind a
garbage collector and C++ does not: copies, allocations, reference counts, repeated evaluation and
code the optimiser cannot vectorise. This file shows both sides with measurements. Expression
templates and compile-time computation are in
`.claude/skills/cpp-templates-generic-programming/SKILL.md`.

## Contents

1. Pure functions and immutability
2. Persistent data structures and their hidden recursion
3. Chaining fallible steps: `std::optional` and `std::expected` (C++23)
4. Ranges pipelines: what they cost to run
5. Ranges pipelines: what they cost to compile
6. Lazy evaluation and memoisation
7. Review questions
8. Sources

## 1. Pure functions and immutability

A pure function's result depends only on its arguments, and it changes nothing outside itself
(F.8, "Prefer pure functions"). Pure functions are what make the rest of this skill work: they are
tested with a table of inputs and outputs, they can run on any thread, and a replay of their inputs
reproduces their outputs (`low-latency-architecture.md`, section 5).

Immutability is where the cost appears. "Return a new version instead of changing the old one" is
free for small, trivially copyable values (a price, a quote, a limit set) and expensive for
containers: a new version of a vector is a new allocation and an O(n) copy. Passing by value lets
the caller choose, per call, whether to pay:

```cpp
// C++17
#include <cassert>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <new>
#include <utility>
#include <vector>

// Counting hook for a test (not for production).
static std::size_t g_allocations = 0;
void* operator new(std::size_t n) {
    ++g_allocations;
    if (void* p = std::malloc(n ? n : 1)) return p;
    throw std::bad_alloc{};
}
void operator delete(void* p) noexcept { std::free(p); }
void operator delete(void* p, std::size_t) noexcept { std::free(p); }

using Levels = std::vector<std::int64_t>;

// Pure: the result depends only on the arguments, and nothing outside is modified.
// Taking the snapshot by value lets the caller choose: copy it (old version kept) or move it in.
[[nodiscard]] Levels with_level(Levels book, std::size_t i, std::int64_t qty) {
    book[i] = qty;
    return book;  // a by-value parameter is moved on return, never copied
}

int main() {
    Levels book(64, 0);

    std::size_t before = g_allocations;
    const Levels kept = book;                // the old version stays: copies need new storage
    Levels next = with_level(kept, 3, 500);
    const std::size_t copy_calls = g_allocations - before;

    before = g_allocations;
    next = with_level(std::move(next), 4, 700);  // old version not needed: moved, no new storage
    const std::size_t move_calls = g_allocations - before;

    before = g_allocations;
    next[5] = 900;  // plain in-place update
    const std::size_t inplace_calls = g_allocations - before;

    // The library may merge or omit its calls to operator new, so only zero is portable to assert.
    std::printf("operator new calls: copy path %zu, move path %zu, in place %zu\n", copy_calls, move_calls,
                inplace_calls);
    assert(move_calls == 0 && inplace_calls == 0);
    assert(kept[3] == 0 && next[3] == 500 && next[4] == 700 && next[5] == 900);
}
```

What it printed for the copy path (two vector copies: `kept`, and the by-value parameter):

| Build | `operator new` calls counted |
|---|---|
| GCC 16.2 `-O0` | 2 |
| GCC 16.2 `-O1` | 0 |
| GCC 16.2 `-O2` | 1 |
| Clang 23.1 `-O2` (libstdc++ 15 and libc++ 23) | 2 |
| MSVC 19.51 `/O2` | 2 |

The move path and the in-place update counted 0 everywhere. The GCC rows are not a counting
error: `std::allocator::allocate` obtains storage from `::operator new` but "it is unspecified when
and how this function is called" (cppreference, citing the C++20 wording), which lets an
implementation merge or omit the calls, and [expr.new] lets it omit calls to a replaceable
allocation function. Two consequences:

- **Allocation-counting tests assert zero, not exact counts**, and they are built with the same
  optimisation flags as production; at `-O1` GCC removed allocations that `-O0` performs.
- **The design lesson holds regardless**: keep the pure interface, and let the caller move the old
  version in when it does not need it; mutate in place inside a hot loop where nobody else can see
  the intermediate states.

A common shape is a functional core with an imperative shell: decisions (risk verdicts, order
generation, pricing) are pure functions of the current state and the event; the shell owns the
state, applies the decision in place, and does the I/O.

## 2. Persistent data structures and their hidden recursion

A persistent structure keeps old versions valid by sharing the unchanged parts. In C++ the sharing
is usually `std::shared_ptr`, which brings three costs: one allocation per node, an atomic
read-modify-write on every copy and destruction of a pointer (`.claude/rules/cpp/hot-path.md`), and a
pointer chase per node on traversal. A fourth is easy to miss: the default destructor of a linked
structure releases node after node recursively. A list of 1,000,000 nodes built with the default
destructor crashed with `SIGSEGV` on GCC 16.2 and Clang 23.1, and AddressSanitizer reported a
`stack-overflow` inside `shared_ptr`'s release. The fix is to unlink iteratively while this list is
the sole owner:

```cpp
// C++17
#include <cassert>
#include <cstddef>
#include <memory>
#include <utility>

// An immutable list whose versions share their tails: nodes are never changed after construction
// except by the destructor below. Prepending is O(1) and allocates one node. Single-threaded.
template <class T>
class List {
    struct Node {
        T value;
        std::shared_ptr<Node> next;
    };

public:
    List() = default;
    List(const List&) = default;
    List& operator=(const List&) = default;
    List(List&&) noexcept = default;
    List& operator=(List&&) noexcept = default;

    // The default destructor would release node after node recursively, one stack frame per
    // node, and overflow the stack on a long list. Unlink iteratively while we are the sole owner.
    ~List() {
        std::shared_ptr<Node> cur = std::move(head_);
        while (cur && cur.use_count() == 1) {
            // The node holds the only reference to its successor: detach it before `cur` dies.
            std::shared_ptr<Node> next = std::move(cur->next);
            cur = std::move(next);
        }
    }

    [[nodiscard]] List push_front(T v) const { return List{std::make_shared<Node>(Node{std::move(v), head_})}; }
    [[nodiscard]] bool empty() const noexcept { return head_ == nullptr; }
    [[nodiscard]] const T& front() const { return head_->value; }
    [[nodiscard]] List pop_front() const { return List{head_->next}; }

private:
    explicit List(std::shared_ptr<Node> h) : head_(std::move(h)) {}
    std::shared_ptr<Node> head_;
};

int main() {
    const List<int> a = List<int>{}.push_front(1).push_front(2);
    const List<int> b = a.push_front(3);  // b shares a's nodes
    assert(b.front() == 3 && b.pop_front().front() == 2 && a.front() == 2);

    List<int> big;
    for (int i = 0; i < 1'000'000; ++i) big = big.push_front(i);
    assert(big.front() == 999'999);
}  // `big` is destroyed without deep recursion
```

The nodes are `Node`, not `const Node`: the destructor moves `next` out of a node, and modifying an
object created `const` is undefined behaviour even through a `const_cast`. The list is immutable
through its interface instead. `use_count()` is reliable for this test only because the list is
used by one thread. On a hot path, a persistent structure is usually the wrong tool: an immutable
snapshot built off the path and published as one pointer, or a flat array copied per change, costs
less per read (`low-latency-architecture.md`, section 6).

## 3. Chaining fallible steps: `std::optional` and `std::expected` (C++23)

C++23 added monadic operations, so a sequence of steps that may each fail reads as a pipeline
instead of nested checks:

| Operation | On `std::optional` | On `std::expected` |
|---|---|---|
| `and_then(f)` | `f(value)` returns another optional | `f(value)` returns another expected with the same error type |
| `transform(f)` | wraps `f(value)` | wraps `f(value)` |
| `or_else(f)` | runs `f()` when empty | runs `f(error)` when there is an error |
| `transform_error(f)` | (none) | maps the error type, for a layer boundary |

Feature-test macros and first library versions (cppreference compiler-support table):
`__cpp_lib_optional >= 202110L` (libstdc++ 12, libc++ 14, MSVC 19.32) and
`__cpp_lib_expected >= 202211L` (libstdc++ 13, libc++ 17, MSVC 19.36). All three libraries checked
here define them in C++23 mode.

```cpp
// C++23
#include <cassert>
#include <charconv>
#include <cstdint>
#include <expected>
#include <optional>
#include <string_view>
#include <system_error>

#if !defined(__cpp_lib_expected) || __cpp_lib_expected < 202211L
#error "needs the monadic operations of std::expected (C++23, __cpp_lib_expected >= 202211L)"
#endif

enum class OrderError : std::uint8_t { bad_number, zero_qty, too_large, unknown_symbol };

struct Order {
    std::uint32_t symbol;
    std::int64_t qty;
};

// Each step is a small pure function; the error type is one byte.
std::expected<std::int64_t, OrderError> parse_qty(std::string_view text) {
    std::int64_t v = 0;
    const auto [ptr, ec] = std::from_chars(text.data(), text.data() + text.size(), v);
    if (ec != std::errc{} || ptr != text.data() + text.size()) return std::unexpected(OrderError::bad_number);
    return v;
}

std::expected<std::int64_t, OrderError> check_qty(std::int64_t q) {
    if (q == 0) return std::unexpected(OrderError::zero_qty);
    if (q > 1'000'000) return std::unexpected(OrderError::too_large);
    return q;
}

std::optional<std::uint32_t> lookup_symbol(std::string_view s) {
    if (s == "ABC") return 7u;
    return std::nullopt;
}

std::expected<Order, OrderError> make_order(std::string_view sym, std::string_view qty_text) {
    // optional -> expected: an absent symbol becomes an error value.
    const std::optional<std::uint32_t> symbol = lookup_symbol(sym);
    if (!symbol) return std::unexpected(OrderError::unknown_symbol);
    return parse_qty(qty_text)
        .and_then(check_qty)                                                  // may fail
        .transform([&](std::int64_t q) { return Order{*symbol, q}; });        // cannot fail
}

int main() {
    static_assert(sizeof(std::expected<std::int64_t, OrderError>) == 2 * sizeof(std::int64_t));
    assert(make_order("ABC", "500").value().qty == 500);
    assert(make_order("ABC", "5x").error() == OrderError::bad_number);
    assert(make_order("ABC", "0").error() == OrderError::zero_qty);
    assert(make_order("XYZ", "1").error() == OrderError::unknown_symbol);

    // optional's monadic operations (C++23): transform maps the value, value_or ends the chain.
    const auto lot = lookup_symbol("ABC").transform([](std::uint32_t id) { return id * 100; }).value_or(0);
    assert(lot == 700);

    // transform_error converts the error type at a layer boundary.
    const std::expected<std::int64_t, std::errc> outer =
        parse_qty("x").transform_error([](OrderError) { return std::errc::invalid_argument; });
    assert(outer.error() == std::errc::invalid_argument);
}
```

**Cost note.** Each step is an ordinary call that the compiler can inline; the chain adds one test
of the "has value" flag per step. The result's size is the cost to watch: 16 bytes here with a
one-byte error, 40 with a `std::string` error on libstdc++ and MSVC
(`error-strategy.md`, section 1). Below C++23, the same shape is written with early returns, or
with Boost.Outcome or `tl::expected`-style libraries; do not add a second error mechanism to a code
base that already has one (`.claude/rules/cpp/error-handling.md`).

## 4. Ranges pipelines: what they cost to run

Views (`std::views::filter`, `transform`, `take`, ...) are lazy and do not allocate: an element is
computed when the loop asks for it. That does not make them free, and some costs are surprising.

**A transform before a filter runs twice for every element that passes.** The filter's predicate
reads the transformed element, then the loop body reads it again:

```cpp
// C++20
#include <algorithm>
#include <cassert>
#include <ranges>
#include <vector>

int main() {
    const std::vector<int> prices{101, 99, 104, 98, 107};
    int calls = 0;
    auto adjust = [&calls](int p) { ++calls; return p * 2; };  // stands in for real work

    // transform before filter: the predicate reads each transformed element, and the loop body
    // reads it again, so the transform runs twice for every element that passes.
    int sum1 = 0;
    for (int v : prices | std::views::transform(adjust) | std::views::filter([](int v) { return v > 200; }))
        sum1 += v;
    const int calls_transform_first = calls;

    // filter on the source, then transform: one call per element that passes.
    calls = 0;
    int sum2 = 0;
    for (int v : prices | std::views::filter([](int p) { return p > 100; }) | std::views::transform(adjust))
        sum2 += v;
    const int calls_filter_first = calls;

    assert(sum1 == sum2);
    assert(calls_transform_first == 5 + 3);  // 5 for the predicate, 3 again for the loop body
    assert(calls_filter_first == 3);
}
```

The counts are the same on libstdc++, libc++ and the Microsoft STL. Filter on the cheapest
expression first; if the transformed value is needed by the predicate, compute it once in a plain
loop.

**`filter` followed by `take(n)` searches past the n-th match.** After the n-th element the loop
increments the iterator (which, for a filter, searches for the next match) before it compares with
the end. Section 6 shows 7 elements inspected where 5 would do. With
`views::iota(0, 1'000'000) | filter(x < 3) | take(3)` all 1,000,000 elements were inspected; with
an unbounded source and no fourth match, the loop never ends.

**Other rules from the standard:**

- `filter_view::begin()` finds the first match and caches it, so it is not `const`: a `const`
  filter view cannot be iterated, and a function taking `const auto&` cannot accept one.
- A view does not own its source (except `owning_view`): returning `vec | views::filter(...)` from a
  function where `vec` is a local is a dangling view.
- A pipeline ending in `take` over `filter` is not a common range, so
  `std::vector(v.begin(), v.end())` does not compile; `std::ranges::to<std::vector<T>>(v)` (C++23)
  does. On this filter-and-take pipeline it evaluated the predicate 12 times to produce 3 elements
  from 7 inputs (the same count on the three libraries), where a single loop evaluated it 7 times.
  Materialising with `ranges::to` can walk the range more than once; do not put side effects in
  predicates.

**What the optimiser does with it.** The same function written as a loop and as
`v | filter(x > 0) | transform(x * 3)`, summed, compiled at `-O2`:

| Compiler | hand-written loop | pipeline |
|---|---|---|
| Clang 23.1 | vectorised (SSE2 compare, mask and add) | scalar search loop, one element at a time |
| GCC 16.2 (also at `-O3`) | scalar | scalar |

A pipeline is a reasonable default outside the hot path, where it states the intent. On the hot
path, compare the assembly of the pipeline with a plain loop, then measure
(`.claude/skills/cpp-profiling-observability/references/method-and-benchmarking.md`).

## 5. Ranges pipelines: what they cost to compile

One compilation of each file with GCC 16.2, `-std=c++20 -O2 -ftime-report`, on Compiler Explorer
(wall time of one run, not a benchmark):

| Translation unit | total | parsing |
|---|---|---|
| the loop, with `<span>` | 0.15 s | 0.13 s |
| the same loop, also including `<ranges>` | 0.35 s | 0.27 s |
| the filter and transform pipeline | 0.51 s | 0.39 s |

Most of the cost is the header, paid by every translation unit that includes it; each distinct
pipeline adds its instantiations. Precompiled headers or modules remove the repeated parsing; the
measurement method for a whole project (`-ftime-trace` with ClangBuildAnalyzer, `vcperf`) is in
`.claude/skills/cpp-templates-generic-programming/references/compile-cost-and-diagnostics.md`.

## 6. Lazy evaluation and memoisation

Laziness moves work to the point of use and skips work nobody uses. Two standard tools: views,
and coroutine generators (`std::generator`, C++23: libstdc++ 14, MSVC 19.43; not in libc++ 23).

```cpp
// C++23
#include <cassert>
#include <cstdint>
#include <ranges>
#include <vector>
#include <version>
#if defined(__cpp_lib_generator) && __cpp_lib_generator >= 202207L
#include <generator>
#endif

// Lazy with views: nothing runs until the loop pulls a value, and take(3) ends the work early.
std::vector<std::int64_t> first_three_large(const std::vector<std::int64_t>& sizes, int& inspected) {
    auto large = sizes | std::views::filter([&inspected](std::int64_t s) { ++inspected; return s >= 1000; })
                       | std::views::take(3);
    std::vector<std::int64_t> out;
    out.reserve(3);
    for (std::int64_t s : large) out.push_back(s);  // one pass over the pipeline
    return out;
}

#if defined(__cpp_lib_generator) && __cpp_lib_generator >= 202207L
// Lazy with a coroutine (C++23 std::generator; not in libc++ 23): an unbounded sequence.
// The coroutine frame is allocated when the generator is created unless the compiler elides it.
std::generator<std::uint64_t> order_ids(std::uint64_t first) {
    for (std::uint64_t id = first;; ++id) co_yield id;
}
#endif

int main() {
    int inspected = 0;
    const auto r = first_three_large({5, 1500, 7, 2000, 9000, 3, 4000}, inspected);
    assert((r == std::vector<std::int64_t>{1500, 2000, 9000}));
    // 7, not 5: after the third match the loop increments the iterator, which searches for a
    // fourth match (3, then 4000), before it compares with the end of take(3).
    assert(inspected == 7);

#if defined(__cpp_lib_generator) && __cpp_lib_generator >= 202207L
    std::uint64_t sum = 0;
    for (std::uint64_t id : order_ids(100) | std::views::take(3)) sum += id;
    assert(sum == 100 + 101 + 102);
#endif
}
```

Costs to know:

- **A coroutine frame is allocated with `operator new`** unless the compiler can prove the
  coroutine's lifetime is nested in the caller's and elide it (cppreference, Coroutines);
  `std::generator` accepts an allocator as its third template parameter. Create generators off the
  hot path, or measure the allocation away with a counting `operator new`.
- **A suspended coroutine keeps references alive only as references.** By-reference parameters and
  a lambda's captures are not copied into the frame; if the referenced object dies before the
  coroutine resumes, the coroutine reads freed memory (cppreference, Coroutines). Local variables,
  by contrast, live in the frame and survive suspension.
- **Laziness moves the cost, it does not remove it.** A lazy pipeline evaluated on the hot path costs
  there; one evaluated twice costs twice (section 4).

Memoisation caches the results of a pure function. It trades memory for time, needs a key type with
a hash or an order (`std::hash` has no specialisation for `std::tuple` in libstdc++ 16, libc++ 23 or
MSVC 19.51, even in C++26 mode, so `std::unordered_map<std::tuple<...>, R>` does not compile without
a hash of your own), grows without bound unless evicted, and is shared state that needs a lock or a
thread-local cache once threads call it. On a hot path, a table computed at start-up or at compile
time (`constexpr`) usually beats a cache filled on demand.

## 7. Review questions

- Which functions are pure? Is the state they need passed in, or read from a global?
- Where a "new version" is returned, does the caller move the old one in when it no longer needs
  it, or is a container copied per update on a hot path?
- Does any linked or recursive structure rely on the default destructor for long chains?
- In each pipeline: does a transform precede a filter? Does `take` follow a filter over a large or
  unbounded source? Is a view returned that refers to a local?
- On the hot path: was the pipeline's assembly compared with a loop, and was the difference
  measured?
- Does a generator or other coroutine allocate per call on the hot path? Does it take references
  that may dangle across a suspension?

## 8. Sources

Checked on 2026-11-30:

- cppreference: `std::optional` (monadic operations, `__cpp_lib_optional`), `std::expected`
  (`__cpp_lib_expected`), C++23 compiler-support table, `filter_view` (cached `begin`, not `const`),
  `std::generator` (`__cpp_lib_generator` 202207L, allocator parameter), Coroutines (state
  allocation and elision, reference parameters, captures), `std::allocator::allocate` ("unspecified
  when and how"), `std::hash`.
- The C++ working draft, [expr.new] paragraph 14 (an implementation may omit a call to a replaceable
  global allocation function), via eel.is.
- C++ Core Guidelines: F.8.
- Measured on Compiler Explorer: allocation counts (GCC 16.2 at three levels, Clang 23.1 with both
  libraries, MSVC 19.51), the transform-filter call counts, the filter-take inspection counts
  (including the 1,000,000-element case), the `ranges::to` predicate count (three libraries), the
  assembly of the loop and the pipeline (GCC 16.2 at `-O2` and `-O3`, Clang 23.1 at `-O2`), the
  `-ftime-report` totals, the recursive-destructor crash (GCC 16.2, Clang 23.1, and GCC with
  AddressSanitizer), and the `std::hash<std::tuple>` compile failures. All five published examples
  were compiled with warnings as errors on GCC 16.2, Clang 23.1 (libstdc++ and libc++) and MSVC
  19.51, and run, also under AddressSanitizer and UndefinedBehaviorSanitizer; the generator branch
  runs where `__cpp_lib_generator` is defined (not on libc++ 23).
- Books consulted for topics: *Functional Programming Using Modern C++* (chapters 4, 5, 14),
  *Software Architecture with C++* (chapter 5, ranges), *Clean C++* (chapter 7). Errors found in
  them are listed in the kit's review log for this skill.
