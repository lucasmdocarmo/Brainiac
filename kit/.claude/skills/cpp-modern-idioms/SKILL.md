---
name: cpp-modern-idioms
description: Everyday modern C++ idioms with the standard each one needs - ownership with smart pointers, RAII and scope guards, move semantics, templates from SFINAE to concepts, containers and algorithms, lambdas, threads and locks, and error handling with optional, variant and expected. Use when writing or modernising C++ code and you need the idiomatic form for the standard the repo builds with.
---

# Modern C++ idioms

The idioms that make up day-to-day C++ since C++11, each tagged with the standard that introduced it.
Every example on this page is a complete translation unit and was compiled without warnings on GCC 16.2,
Clang 23.1 and MSVC 19.51 (`-Wall -Wextra -Wpedantic -Werror`, `/W4 /WX /permissive-`) on 2026-11-25,
with the standard named above it, and again on 2026-11-30 at `-O2` with Clang 23.1 also on libc++,
run on all three and under AddressSanitizer and UndefinedBehaviorSanitizer on GCC and Clang.

Before using an idiom, check the standard the repo builds with (`.claude/skills/cpp-standards/SKILL.md`):
a tag such as (C++20) means it does not compile below that. For the rule behind an idiom, see
`.claude/skills/cpp-coding-standards/SKILL.md`.

## Ownership

Who destroys an object is part of its type.

| You need | Use | Since |
|---|---|---|
| One owner | a value, or `std::unique_ptr<T>` made with `std::make_unique` | C++11, `make_unique` C++14 |
| Several owners, lifetime ends with the last | `std::shared_ptr<T>` made with `std::make_shared` | C++11 |
| To look at a shared object without keeping it alive | `std::weak_ptr<T>`, then `lock()` | C++11 |
| To look at an object someone else owns | `T&`, or `T*` when it may be null | always |
| To look at a run of objects or characters | `std::span<T>`, `std::string_view` | C++20, C++17 |

```cpp
// C++14
#include <memory>
#include <string>
#include <utility>
#include <vector>

struct Node {
    explicit Node(std::string name) : name(std::move(name)) {}

    std::string name;
    std::vector<std::shared_ptr<Node>> children;   // a parent owns its children
    std::weak_ptr<Node> parent;                    // a child only observes its parent: no cycle
};

std::shared_ptr<Node> add_child(const std::shared_ptr<Node>& parent, std::string name) {
    auto child = std::make_shared<Node>(std::move(name));
    child->parent = parent;
    parent->children.push_back(child);
    return child;
}

std::string parent_name(const Node& node) {
    if (const auto parent = node.parent.lock()) {   // a shared_ptr, or empty if the parent is gone
        return parent->name;
    }
    return {};
}

int main() {
    auto root = std::make_shared<Node>("root");
    const auto leaf = add_child(root, "leaf");

    auto owner = std::make_unique<Node>("solo");    // one owner
    auto moved = std::move(owner);                  // ownership moves; `owner` is now null
    return parent_name(*leaf) == "root" && moved && !owner ? 0 : 1;
}
```

- Two `shared_ptr`s that point at each other never free anything. Break the cycle with a `weak_ptr`.
- Pass a smart pointer to a function only when the function takes part in ownership. A function that
  just uses the object takes `T&` or `const T&`.
- `shared_ptr` copies are thread-safe on the control block, not on the object it points to.
- On a hot path, every copy and destruction of a `shared_ptr` is an atomic update of a count that
  other threads may share (`.claude/rules/cpp/hot-path.md`). Pass `const T&` or `T*` to code that only
  uses the object, and copy the `shared_ptr` only where ownership is really taken.

## RAII and scope guards

Acquire in a constructor, release in the destructor, and every exit path cleans up. Prefer a type that
already does this (`std::vector`, `std::unique_ptr`, `std::lock_guard`, `std::fstream`) to writing one.
`std::fstream` closes its file in its destructor: a wrapper that only calls `close()` adds nothing.

A scope guard runs a clean-up when the scope ends, for the one-off case with no ready-made type:

```cpp
// C++17
#include <utility>

template <typename F>
class [[nodiscard]] ScopeGuard {
public:
    explicit ScopeGuard(F cleanup) : cleanup_(std::move(cleanup)) {}
    ~ScopeGuard() {
        if (active_) cleanup_();        // must not throw: it may run during stack unwinding
    }

    ScopeGuard(const ScopeGuard&) = delete;
    ScopeGuard& operator=(const ScopeGuard&) = delete;

    void dismiss() noexcept { active_ = false; }

private:
    F cleanup_;
    bool active_ = true;
};

int main() {
    int open_handles = 1;
    {
        ScopeGuard guard([&]() noexcept { --open_handles; });   // class template argument deduction: C++17
        // ... work that may return early or throw ...
    }
    return open_handles;   // 0: the guard ran
}
```

## Move semantics

A move transfers a resource instead of copying it (C++11). Three rules cover most of it:

1. **Write no special members when the members already manage themselves** (rule of zero).
2. **If you write one of destructor, copy or move, write all five**, and make the moves `noexcept`:
   `std::vector` copies instead of moving when it reallocates if the move constructor may throw.
3. **`std::move` does not move**: it casts to an rvalue so that a move constructor or assignment can be
   chosen. On a `const` object it silently selects the copy. After a move, only assign to or destroy
   the object, unless its type documents more.

```cpp
// C++17
#include <cstddef>   // std::byte: C++17
#include <memory>
#include <string>
#include <utility>
#include <vector>

class Message {
public:
    Message(std::string topic, std::vector<std::byte> payload)
        : topic_(std::move(topic)), payload_(std::move(payload)) {}   // sink parameters: take by value, move in

    const std::string& topic() const noexcept { return topic_; }
    std::size_t size() const noexcept { return payload_.size(); }

    // Rule of zero: string and vector already copy, move and clean up correctly.

private:
    std::string topic_;
    std::vector<std::byte> payload_;
};

// Perfect forwarding: pass arguments on with their value category intact.
template <typename T, typename... Args>
std::unique_ptr<T> make_owned(Args&&... args) {
    return std::make_unique<T>(std::forward<Args>(args)...);
}

int main() {
    std::vector<std::byte> bytes(64);
    auto message = make_owned<Message>("orders", std::move(bytes));   // bytes is moved from here

    std::vector<Message> queue;
    queue.push_back(std::move(*message));
    return queue.front().size() == 64 ? 0 : 1;
}
```

Don't write `return std::move(local);`: returning a local by name already moves or elides, and the
`std::move` prevents the elision.

## Templates: from SFINAE to concepts

| Task | Before C++20 | C++20 |
|---|---|---|
| Restrict a template to some types | `std::enable_if_t<...>` (SFINAE) | a concept, or a `requires` clause |
| Branch on a type inside a template | tag dispatch, specialisation | `if constexpr` (C++17) |
| Apply an operation to every argument of a pack | recursion | fold expression (C++17) |
| Different behaviour for one type of a function template | overload it (never specialise it) | overload, ranked by constraints |

```cpp
// C++20
#include <concepts>
#include <iostream>
#include <string>
#include <type_traits>

template <typename T>
concept Number = std::integral<T> || std::floating_point<T>;

template <Number T>
constexpr T twice(T value) { return value + value; }

// C++17 spelling of the same restriction:
template <typename T, std::enable_if_t<std::is_arithmetic_v<T>, int> = 0>
constexpr T twice_cpp17(T value) { return value + value; }

// Fold expression (C++17): one expression for the whole pack.
template <Number... Ts>
constexpr auto sum(Ts... values) { return (values + ... + 0); }

// if constexpr (C++17): the branch not taken is not instantiated.
template <typename T>
std::string describe(const T& value) {
    if constexpr (std::is_arithmetic_v<T>) {
        return std::to_string(value);
    } else {
        return std::string{value};
    }
}

int main() {
    static_assert(twice(21) == 42);
    static_assert(twice_cpp17(1.5) == 3.0);
    static_assert(sum(1, 2, 3) == 6);
    std::cout << describe(7) << ' ' << describe("seven") << '\n';
}
```

Static polymorphism without a virtual call uses the curiously recurring template pattern (CRTP): the
base is a template on the derived class and calls into it through `static_cast<Derived&>(*this)`. In
C++23 an explicit object parameter (`this Self&& self`) does the same without the template base.

## Containers and algorithms

Start with `std::vector`. Pick another container for a reason you can state: ordered keys (`std::map`,
`std::set`), average constant-time lookup (`std::unordered_map`), a fixed size known at compile time
(`std::array`), insertion at both ends (`std::deque`).

```cpp
// C++20
#include <algorithm>
#include <map>
#include <numeric>
#include <ranges>
#include <string>
#include <vector>

int main() {
    std::vector<int> values{5, 2, 8, 1, 9, 3};

    std::ranges::sort(values);                                   // C++20: the whole container, no iterator pair
    const bool has_eight = std::ranges::find(values, 8) != values.end();

    std::erase_if(values, [](int v) { return v < 3; });          // C++20; before: v.erase(std::remove_if(...), v.end())

    const int total = std::accumulate(values.begin(), values.end(), 0);

    int doubled_big = 0;
    for (const int v : values | std::views::filter([](int x) { return x > 4; })
                              | std::views::transform([](int x) { return x * 2; })) {
        doubled_big += v;                                        // views are lazy: nothing is copied
    }

    std::map<std::string, int> stock;
    stock.try_emplace("bolts", 40);                              // C++17: inserts only if the key is absent
    stock.insert_or_assign("nuts", 12);                          // C++17: inserts or overwrites
    if (const auto it = stock.find("bolts"); it != stock.end()) {   // if with initializer: C++17
        it->second += 1;
    }
    for (const auto& [name, count] : stock) {                    // structured bindings: C++17
        doubled_big += count == 0 ? static_cast<int>(name.size()) : 0;
    }

    return has_eight && total == 25 && doubled_big == 44 && stock.contains("nuts") ? 0 : 1;   // contains: C++20
}
```

- **Inserting into a `std::vector` can move every element**: when it reallocates, all iterators,
  pointers and references into it are invalid. `reserve` up front when the size is known, and never
  keep an iterator across an insertion.
- **Never erase inside a range-for.** Use `std::erase_if`, or the `it = c.erase(it)` loop.
- **`map[key]` inserts** a default value when the key is missing. Use `find`, `contains` or `at` to look.
- **A view does not own.** Don't return a view of a local container, and don't build a pipeline on a
  temporary.
- **Node-based containers allocate per element.** On 2026-11-30, 1000 inserts into a `std::map`,
  `std::list` or `std::unordered_map` made 1000 node allocations on libstdc++ 16, libc++ 23 and the
  MSVC STL 19.51 (a counting `operator new`; the unordered map also reallocated its bucket array as
  it grew), while a `std::vector` reserved up front made none. On a
  hot path, reserve, use a contiguous or flat container, or give the node container a pool
  (`.claude/skills/cpp-stl/references/containers.md`).

## Lambdas

| Form | Meaning | Since |
|---|---|---|
| `[x]`, `[&x]` | capture one variable by copy, by reference | C++11 |
| `[=]`, `[&]` | capture everything used, by copy or by reference | C++11 |
| `[p = std::move(ptr)]` | init-capture: move into the lambda, or capture an expression | C++14 |
| `[](auto a, auto b)` | generic lambda | C++14 |
| `[*this]` | capture a copy of the current object | C++17 |
| `[]<typename T>(std::vector<T>& v)` | lambda with explicit template parameters | C++20 |

```cpp
// C++20
#include <functional>
#include <memory>
#include <utility>
#include <vector>

std::function<int()> make_counter(int start) {
    return [count = start]() mutable { return count++; };    // owns its state: safe to return
}

int main() {
    auto next = make_counter(10);

    auto resource = std::make_unique<int>(42);
    auto reader = [res = std::move(resource)] { return *res; };   // a move-only lambda (C++14)

    constexpr auto square = [](int n) { return n * n; };          // usable in constant expressions: C++17
    static_assert(square(5) == 25);

    auto size_of = []<typename T>(const std::vector<T>& v) { return v.size(); };   // C++20

    return next() == 10 && next() == 11 && reader() == 42 && size_of(std::vector<int>{1, 2}) == 2 ? 0 : 1;
}
```

- **A lambda that outlives its scope must not capture by reference.** Returned, stored, or handed to
  another thread: capture by copy or move what it needs.
- **Inside a member function `[=]` captures `this`, not a copy of the object.** Write `[this]` or
  `[*this]` so the reader can see which one you mean; implicit capture of `this` by `[=]` is deprecated
  since C++20.
- `std::function` type-erases and may allocate. Take a template parameter (or `auto`) when the callable
  does not need to be stored. It keeps a callable in place only up to a library-specific size,
  measured on 2026-11-30 with a counting `operator new`: 16 bytes in libstdc++ 16, and only for a
  trivially copyable callable (a lambda capturing a `std::string` allocated); 24 bytes in libc++ 23;
  48 bytes in the MSVC STL 19.51. A larger callable allocates when the wrapper is built and again
  when it is copied, which matters on a hot path (`.claude/rules/cpp/hot-path.md`).

## Threads, locks and atomics

```cpp
// C++20
#include <atomic>
#include <condition_variable>
#include <mutex>
#include <optional>
#include <queue>
#include <thread>
#include <utility>

template <typename T>
class Channel {
public:
    void send(T value) {
        {
            std::lock_guard lock(mutex_);               // class template argument deduction: C++17
            queue_.push(std::move(value));
        }
        ready_.notify_one();
    }

    // Blocks until a value arrives; empty when the channel is closed and drained.
    std::optional<T> receive() {
        std::unique_lock lock(mutex_);
        ready_.wait(lock, [this] { return closed_ || !queue_.empty(); });   // always wait with a predicate
        if (queue_.empty()) return std::nullopt;
        T value = std::move(queue_.front());
        queue_.pop();
        return value;
    }

    void close() {
        {
            std::lock_guard lock(mutex_);
            closed_ = true;
        }
        ready_.notify_all();
    }

private:
    std::mutex mutex_;
    std::condition_variable ready_;
    std::queue<T> queue_;
    bool closed_ = false;
};

int main() {
    Channel<int> channel;
    std::atomic<int> total{0};

    {
        std::jthread consumer([&] {                     // C++20: joins in its destructor
            while (const auto value = channel.receive()) total += *value;
        });
        for (int i = 1; i <= 4; ++i) channel.send(i);
        channel.close();
    }                                                   // consumer has finished here

    return total.load() == 10 ? 0 : 1;
}
```

- **A `std::thread` that is still joinable when it is destroyed ends the program.** Join it, or use
  `std::jthread` (C++20).
- **Take several mutexes with one `std::scoped_lock`** (C++17), never one after another.
- **Leave atomics on the default ordering** (`memory_order_seq_cst`) unless a measurement shows the
  cost and the weaker ordering is proven correct. A relaxed counter is fine; a relaxed flag that
  publishes data is a bug.
- **`volatile` is not synchronisation.** It is for memory-mapped hardware.
- Run concurrent code under ThreadSanitizer (`.claude/brainiac/cpp.md`, "Commands").

## Reporting failure

| Situation | Use | Since |
|---|---|---|
| A value that may be absent, and absence is normal | `std::optional<T>` | C++17 |
| One of a closed set of alternatives | `std::variant<A, B>` with `std::visit` | C++17 |
| A result or the reason it failed, without exceptions | `std::expected<T, E>` | C++23 |
| A failure the caller cannot handle locally | an exception derived from `std::exception` | always |

```cpp
// C++23
#include <charconv>
#include <expected>
#include <optional>
#include <string>
#include <string_view>
#include <system_error>
#include <type_traits>
#include <variant>

enum class ParseError { empty, not_a_number, out_of_range };

std::expected<int, ParseError> parse_int(std::string_view text) {
    if (text.empty()) return std::unexpected(ParseError::empty);
    int value = 0;
    const auto [end, error] = std::from_chars(text.data(), text.data() + text.size(), value);   // C++17, no locale, no throw
    if (error == std::errc::result_out_of_range) return std::unexpected(ParseError::out_of_range);
    if (error != std::errc{} || end != text.data() + text.size()) return std::unexpected(ParseError::not_a_number);
    return value;
}

std::optional<std::string_view> first_word(std::string_view text) {
    if (text.empty()) return std::nullopt;
    return text.substr(0, text.find(' '));
}

using Setting = std::variant<int, std::string>;

std::string show(const Setting& setting) {
    return std::visit([](const auto& value) -> std::string {
        if constexpr (std::is_same_v<std::decay_t<decltype(value)>, int>) {
            return std::to_string(value);
        } else {
            return value;
        }
    }, setting);
}

int main() {
    const auto port = parse_int("8080");
    const auto bad = parse_int("80a");
    const int with_default = parse_int("").value_or(80);

    return port && *port == 8080
        && !bad && bad.error() == ParseError::not_a_number
        && with_default == 80
        && first_word("alpha beta").value_or("") == "alpha"
        && show(Setting{42}) == "42" && show(Setting{std::string{"on"}}) == "on" ? 0 : 1;
}
```

- **Check before you dereference.** `*opt` and `*exp` on an empty object are undefined behaviour;
  `.value()` throws (`std::bad_optional_access`, `std::bad_expected_access`).
- **Use the repo's one error strategy.** Don't add `std::expected` to a code base that throws, or
  exceptions to one built without them.
- Before C++23, the same shape is a `std::variant<T, E>`, or a small result type of the repo's own.

## Related skills

- `.claude/skills/cpp-standards/SKILL.md`: what each standard from C++11 to C++26 adds, and how to
  stay inside the one a repo uses.
- `.claude/skills/cpp-coding-standards/SKILL.md`: the C++ Core Guidelines rules behind these idioms,
  by number.
- `.claude/skills/cpp-stl/SKILL.md`: the standard library's guarantees in depth (invalidation,
  complexity, allocation).
- `.claude/skills/cpp-templates-generic-programming/SKILL.md`: templates, concepts and type erasure
  beyond the everyday idioms.
