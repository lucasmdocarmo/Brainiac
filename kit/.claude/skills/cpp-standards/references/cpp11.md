# C++11

C++11 is ISO/IEC 14882:2011, approved by ISO in August 2011. It is the largest revision since C++98: move semantics, lambdas, type deduction, variadic templates, a concurrency library with a defined memory model, and most of TR1 moved into `std`. GCC and Clang select it with `-std=c++11` (`-std=gnu++11` adds GNU extensions); GCC 4.8.1 and Clang 3.3 are the first releases their projects list as feature-complete. MSVC has no `/std:c++11` switch: `/std:c++14` is both its default and its lowest selectable mode (Visual Studio 2017 and later support no earlier mode), so C++11 code is built there as C++14. In CMake set `CMAKE_CXX_STANDARD 11`, plus `CMAKE_CXX_STANDARD_REQUIRED ON` (without it CMake silently falls back to an older standard) and `CMAKE_CXX_EXTENSIONS OFF` if GNU extensions are not wanted.

## Language features

GCC and Clang columns come from each project's own status page; where the cppreference table shows a different number it is given in brackets as "cppref". The MSVC column comes from the cppreference table, because Microsoft's conformance table lists C++11 only as a whole (supported from VS 2015, apart from the exceptions shown). Language feature-test macros were standardised later (C++20), so old compilers may support a feature without defining its macro; "none" means no macro exists.

| Feature | What it gives you | Feature-test macro | GCC | Clang | MSVC |
|---|---|---|---|---|---|
| `auto` variables | Type deduced from the initializer | none | 4.4 | 2.9 | VS 2010 |
| `decltype` | Type of an expression or entity without evaluating it | `__cpp_decltype` | 4.3 (4.8.1 for the N3276 call-expression rule) | 2.9 (3.1 for N3276) | VS 2010 partial, VS 2012 |
| Trailing return types | `auto f(args) -> T`; the return type can name the parameters | none | 4.4 | 2.9 | VS 2010 |
| Rvalue references and move semantics | `T&&` binds to temporaries; move constructors and move assignment transfer resources | `__cpp_rvalue_references` | 4.3 (cppref: 4.5 for the final rules) | 2.9 | VS 2010 partial, VS 2012 |
| Reference collapsing and perfect forwarding | `T&&` on a deduced `T` binds to anything; `std::forward` keeps the value category | none (part of rvalue references) | 4.3 | 2.9 | VS 2010 partial, VS 2012 |
| Compiler-generated move members | Implicit and `= default` move constructor and move assignment | none | 4.6 | 3.0 | VS 2015 |
| Ref-qualified member functions | Overload a member on `&` or `&&` object | `__cpp_ref_qualifiers` | 4.8.1 | 2.9 | VS 2015 |
| Lambda expressions | Unnamed function objects with captures | `__cpp_lambdas` | 4.5 | 3.1 | VS 2010 partial, VS 2012 |
| Range-based `for` | Loop over anything with `begin`/`end`, and over arrays | `__cpp_range_based_for` | 4.6 | 3.0 | VS 2012 |
| `nullptr` | Null pointer constant with its own type, `std::nullptr_t` | none | 4.6 | 3.0 (cppref: 2.9) | VS 2010 |
| `constexpr` | Functions and objects usable in constant expressions | `__cpp_constexpr` (200704) | 4.6 | 3.1 | VS 2015 |
| List initialization and `std::initializer_list` | `T{...}` for every type; rejects narrowing conversions | `__cpp_initializer_lists` | 4.4 | 3.1 | VS 2013 |
| Variadic templates | Templates with any number of parameters | `__cpp_variadic_templates` | 4.3 (4.4 for N2555) | 2.9 | VS 2013 |
| Alias templates | `template<class T> using Name = ...;` and `using` as a `typedef` replacement | `__cpp_alias_templates` | 4.7 | 3.0 | VS 2013 |
| `enum class` and fixed underlying type | Scoped enumerators, no implicit conversion to integers, forward declaration | none | 4.4 (4.6 for forward declarations) | 2.9 (3.1 for forward declarations) | VS 2010 partial, VS 2012 |
| `override` and `final` | Checked overriding; stop further overriding or derivation | none | 4.7 | 3.0 (cppref: 2.9) | VS 2005 partial, VS 2012 |
| `= default` and `= delete` | Ask for, or forbid, a special member or overload | none | 4.4 | 3.0 (2.9 for `= delete`) | VS 2013 |
| Delegating constructors | One constructor calls another of the same class | `__cpp_delegating_constructors` | 4.7 | 3.0 | VS 2013 |
| Inheriting constructors | `using Base::Base;` | `__cpp_inheriting_constructors` | 4.8 | 3.3 | VS 2015 |
| Default member initializers | `int x = 0;` inside the class | `__cpp_nsdmi` | 4.7 | 3.0 | VS 2013 |
| `noexcept` specifier and operator | State and query whether a function can throw | none | 4.6 | 3.0 | VS 2015 |
| `static_assert` | Compile-time assertion with a message | `__cpp_static_assert` | 4.3 | 2.9 | VS 2010 |
| `alignas` and `alignof` | Set and query alignment | none | 4.8 (cppref: `alignof` 4.5) | 3.3 (cppref: 3.0 and 2.9) | VS 2015 |
| `thread_local` | One instance of a variable per thread | none | 4.8 | 3.3 | VS 2010 partial, VS 2015 |
| User-defined literals | `operator""_suffix` | `__cpp_user_defined_literals` | 4.7 | 3.1 | VS 2015 |
| Raw string literals | `R"(...)"` with no escape processing | `__cpp_raw_strings` | 4.5 | 3.0 | VS 2013 |
| Unicode string literals | `u8""`, `u""`, `U""` | `__cpp_unicode_literals` | 4.5 (cppref: 4.4) | 3.0 | VS 2015 |
| `char16_t` and `char32_t` | Distinct types for UTF-16 and UTF-32 code units | `__cpp_unicode_characters` | 4.4 | 2.9 | VS 2015 |
| Attribute syntax, `[[noreturn]]` | Standard `[[...]]` notation | `__cpp_attributes`, `__has_cpp_attribute(noreturn)` | 4.8 | 3.3 | VS 2015 |
| `[[carries_dependency]]` | Hint for `memory_order_consume`; removed in the C++26 draft | `__has_cpp_attribute(carries_dependency)` | not implemented | not supported (cppref: accepted from 3.3 with no effect) | the macro is non-zero on MSVC 19.51 (tested); what the compiler does with it is not documented |
| Inline namespaces | Members are also visible in the enclosing namespace | none | 4.4 | 2.9 | VS 2015 |
| Explicit conversion operators | `explicit operator bool()` | none | 4.5 | 3.0 | VS 2013 |
| Unrestricted unions | Union members with non-trivial special members | none | 4.6 | 3.1 (cppref: 3.0) | VS 2015 |
| `long long` | Integer type of at least 64 bits | none | 4.3 (cppref: yes) | 2.9 | VS 2005 |
| `extern template` | Suppress implicit instantiation in a translation unit | none | yes (cppref: 3.3) | 2.9 | Visual C++ 6.0 |
| Right angle brackets | `vector<vector<int>>` without a space | none | 4.3 | 2.9 | VS 2005 |
| Local and unnamed types as template arguments | Local classes and lambdas can be template arguments | none | 4.5 | 2.9 | VS 2010 |
| Memory model and atomic operations | Defined semantics for threads and data races | none | 4.8 (atomics 4.4) | 3.2 (atomics 3.1) | atomics VS 2012; the memory model with the rest of C++11 core language in VS 2015 (Microsoft conformance table: C++03/11 core features "Everything else: VS 2015", the memory model not among the listed exceptions) |
| Thread-safe static local initialization ("magic statics") | A block-scope static is initialized exactly once, even under concurrent first use | `__cpp_threadsafe_static_init` | 4.3 | 2.9 | VS 2015 |

## Library features

No library feature-test macro exists for the C++11 additions (the `__cpp_lib_*` macros start with C++14 features), so the last column is "none" throughout. Test with `__cplusplus >= 201103L`; on MSVC use `_MSVC_LANG`, because `__cplusplus` stays `199711L` there unless `/Zc:__cplusplus` is given.

| Feature | Header | What it gives you | Feature-test macro (if any) |
|---|---|---|---|
| `std::unique_ptr` | `<memory>` | Sole ownership, move-only, optional custom deleter | none |
| `std::shared_ptr`, `std::weak_ptr`, `std::make_shared`, `std::enable_shared_from_this` | `<memory>` | Shared ownership with a control block; non-owning observers | none |
| `std::thread`, `std::this_thread` | `<thread>` | Threads of execution | none |
| `std::mutex`, `std::recursive_mutex`, timed variants, `std::lock_guard`, `std::unique_lock`, `std::lock`, `std::call_once` | `<mutex>` | Mutual exclusion and scoped locking | none |
| `std::condition_variable`, `std::condition_variable_any` | `<condition_variable>` | Block until notified | none |
| `std::future`, `std::promise`, `std::packaged_task`, `std::async` | `<future>` | Results and exceptions passed between threads | none |
| `std::atomic`, `std::atomic_flag`, `std::memory_order` | `<atomic>` | Lock-free primitives and ordering constraints | none |
| `std::chrono::duration`, `time_point`, `system_clock`, `steady_clock` | `<chrono>` | Typed durations and clocks | none |
| `std::ratio` | `<ratio>` | Compile-time rational arithmetic | none |
| Engines, `std::random_device`, distributions | `<random>` | Random number generation | none |
| `std::regex`, `std::smatch`, `regex_match`/`regex_search`/`regex_replace` | `<regex>` | Regular expressions | none |
| `std::tuple`, `std::tie`, `std::get<I>`, `std::make_tuple` | `<tuple>` | Fixed-size heterogeneous collection | none |
| `std::array` | `<array>` | Fixed-size contiguous container with no allocation | none |
| `std::forward_list` | `<forward_list>` | Singly linked list | none |
| `std::unordered_map`, `std::unordered_set` and multi variants | `<unordered_map>`, `<unordered_set>` | Hash tables | none |
| `std::hash` | `<functional>` | Hash function object, specialized for standard types | none |
| `std::function`, `std::bind`, `std::ref`/`std::cref`, `std::mem_fn` | `<functional>` | Type-erased callable, partial application, reference wrappers | none |
| Type traits, `std::enable_if`, `std::is_same`, `std::decay`, `std::result_of` | `<type_traits>` | Compile-time type queries and transformations | none |
| `std::error_code`, `std::error_condition`, `std::system_error` | `<system_error>` | Portable error values | none |
| `std::move`, `std::forward`, `std::move_if_noexcept`, `std::declval` | `<utility>` | Value-category casts | none |
| `emplace`, `emplace_back`, rvalue overloads and `cbegin`/`cend` members | container headers | In-place construction and moves in all containers | none |
| `std::initializer_list` | `<initializer_list>` | View of a braced list of values | none |
| `std::to_string`, `std::stoi`/`stol`/`stoul`/`stof`/`stod` family | `<string>` | Number and string conversion | none |
| `std::begin`, `std::end`, `std::next`, `std::prev`, `std::move_iterator` | `<iterator>` | Free-function iterator access, also for arrays | none |
| `all_of`/`any_of`/`none_of`, `find_if_not`, `copy_if`, `copy_n`, `move`, `shuffle`, `is_partitioned`, `partition_copy`, `partition_point`, `is_sorted`, `is_heap`, `minmax`, `minmax_element`, `is_permutation` | `<algorithm>` | New algorithms | none |
| `std::iota` | `<numeric>` | Fill a range with increasing values | none |
| `int32_t`, `uint64_t`, `intptr_t` and related types | `<cstdint>` | Fixed-width integer types | none |
| `std::exception_ptr`, `current_exception`, `rethrow_exception`, `std::nested_exception` | `<exception>` | Store, transfer and nest exceptions | none |
| `std::nullptr_t` | `<cstddef>` | Type of `nullptr` | none |
| `std::allocator_traits`, `std::scoped_allocator_adaptor` | `<memory>`, `<scoped_allocator>` | Uniform allocator interface; allocator propagation to nested containers | none |
| `std::type_index` | `<typeindex>` | `type_info` wrapper usable as a container key | none |
| `std::wstring_convert`, `std::codecvt_utf8` | `<locale>`, `<codecvt>` | Unicode conversion; deprecated in C++17, removed in the C++26 draft | none |

## Deprecated and removed

- Removed: `export` templates. The keyword stayed reserved and was reused for modules in C++20.
- Removed: `auto` as a storage-class specifier. `auto int x;` is ill-formed; `auto` now means type deduction.
- Removed: the implicit conversion from a string literal to `char*` (it was already deprecated).
- Changed: `std::basic_string` may no longer be reference-counted (copy-on-write), and the standard function objects no longer derive from `std::unary_function`/`std::binary_function`.
- Deprecated: `std::auto_ptr`. Removed in C++17; use `std::unique_ptr`.
- Deprecated: dynamic exception specifications `throw(A, B)` together with `std::unexpected` and `std::set_unexpected`. Removed in C++17; `throw()` survived as a deprecated synonym of `noexcept` and was removed in C++20.
- Deprecated: `register` as a storage-class specifier. Removed in C++17; the keyword stays reserved.
- Deprecated: the implicit copy constructor when the class has a user-declared copy assignment or destructor, and the implicit copy assignment when it has a user-declared copy constructor or destructor. Still deprecated, not removed, in the C++26 draft ([depr.impldec]).
- Deprecated: `std::unary_function`, `std::binary_function`, `std::ptr_fun`, `std::mem_fun`, `std::mem_fun_ref`, `std::bind1st`, `std::bind2nd` and their helper classes. Removed in C++17; use lambdas, `std::bind`, `std::mem_fn`.
- Deprecated: `std::gets`. Removed in C++14.
- Still deprecated from C++98: `++` on `bool` (removed in C++17) and `<strstream>` (removed in the C++26 draft).
- Added in C++11, removed later: the garbage-collection interface (`std::declare_reachable` and related, removed in C++23).

## Use it well

- Write `const auto&` or `auto&` when a copy is not wanted. Plain `auto` deduces a value type, so `auto x = v[i];` copies the element, and with `std::vector<bool>` it yields the proxy class that `operator[]` returns, not a `bool`.
- Treat `std::move` as a cast, not an operation. It only produces an rvalue: applied to a `const` object it silently selects the copy constructor, and a moved-from standard library object is left valid but unspecified.
- Declare move constructors and move assignment `noexcept`. `std::vector` chooses between move and copy with `std::move_if_noexcept` when it reallocates, so a throwing move on a copyable type is replaced by a copy.
- Define no special members when the members manage themselves; if one of copy, move or destructor is declared, declare or delete all five. Relying on the implicit copy next to a user-declared destructor is deprecated, and a user-declared destructor or copy operation suppresses the implicit move.
- Choose braces or parentheses knowingly when a type has an `initializer_list` constructor. List initialization tries that constructor first: `std::vector<int>{10, 20}` has two elements, `std::vector<int>(10, 20)` has ten.
- Use braces to catch narrowing, and avoid `auto` with braces. `auto x = {1};` is a `std::initializer_list<int>`, and the meaning of `auto x{1};` was changed after C++11 (N3922; Clang applies the new rule in every language mode).
- Capture by reference only in lambdas that are used locally. A closure does not extend the lifetime of what it captures, so a returned or stored `[&]` lambda dangles.
- Do not use `[=]` in a member function when members are used. It captures `this` by value, so the members are still accessed through the pointer; write `[this]` or copy the needed members into locals.
- Prefer `std::unique_ptr`; use `std::shared_ptr` only for real shared ownership and break ownership cycles with `std::weak_ptr`. A cycle of `shared_ptr` never reaches a count of zero.
- Prefer `std::make_shared` to `shared_ptr<T>(new T)`, but know the trade-off. It typically makes one allocation for object and control block, and that block is not released until the last `weak_ptr` is gone.
- Never create a second `shared_ptr` from a raw pointer that is already owned. That is undefined behaviour; derive from `std::enable_shared_from_this` (publicly) and call `shared_from_this()` on an object that a `shared_ptr` already owns.
- Join or detach every `std::thread` before it is destroyed. The destructor of a joinable thread calls `std::terminate`.
- Always wait on a condition variable with a predicate, and change the condition under the mutex. `wait` can return spuriously; the predicate overload loops for you.
- Keep the future returned by `std::async`. If it is discarded, its destructor blocks until the task ends, which makes the call synchronous; with the default policy the task may also be deferred until `get` or `wait`.
- Keep C++11 `constexpr` functions to a single `return` statement (use `?:` and recursion), and remember that a C++11 `constexpr` member function is implicitly `const`. Both rules were relaxed in C++14.
- Use `noexcept` only as a promise that will be kept. An exception that leaves a `noexcept` function calls `std::terminate`, and destructors are implicitly `noexcept` since C++11.
- Use `std::function` for stored callables of unknown type, and a template parameter otherwise. It requires a copyable target, may allocate for targets other than function pointers and `reference_wrapper`, and throws `std::bad_function_call` when empty.
- Mark every overrider `override`, use `enum class`, and use `nullptr`. The compiler then rejects signature mismatches, implicit conversions to integers, and null/integer overload confusion.

## Examples

A move-only resource type with `noexcept` moves stored in a `vector`, and a forwarding factory:

```cpp
#include <cstddef>
#include <iostream>
#include <memory>
#include <type_traits>
#include <utility>
#include <vector>

class Buffer {
public:
    explicit Buffer(std::size_t n) : size_(n), data_(new int[n]()) {}
    ~Buffer() { delete[] data_; }
    Buffer(const Buffer&) = delete;
    Buffer& operator=(const Buffer&) = delete;
    Buffer(Buffer&& other) noexcept : size_(other.size_), data_(other.data_) {
        other.size_ = 0;
        other.data_ = nullptr;
    }
    Buffer& operator=(Buffer&& other) noexcept {
        std::swap(size_, other.size_);
        std::swap(data_, other.data_);
        return *this;
    }
    std::size_t size() const noexcept { return size_; }

private:
    std::size_t size_;
    int* data_;
};
static_assert(std::is_nothrow_move_constructible<Buffer>::value, "growth can move");

// C++11 has no std::make_unique; forwarding keeps each argument's value category.
template <typename T, typename... Args>
std::unique_ptr<T> make_owned(Args&&... args) {
    return std::unique_ptr<T>(new T(std::forward<Args>(args)...));
}

int main() {
    std::vector<Buffer> pool;
    for (std::size_t n = 1; n <= 4; ++n) pool.emplace_back(n * 16);  // growth moves
    Buffer extra(8);
    pool.push_back(std::move(extra));  // extra is now empty but still destructible
    std::unique_ptr<Buffer> owned = make_owned<Buffer>(std::size_t{32});
    std::size_t total = owned->size();
    for (const Buffer& b : pool) total += b.size();
    std::cout << pool.size() << " buffers, " << total << " ints\n";
}
```

Braces against parentheses, lambdas with explicit captures, the new algorithms, range-based `for`:

```cpp
#include <algorithm>
#include <functional>
#include <iostream>
#include <iterator>
#include <numeric>
#include <vector>

int main() {
    std::vector<int> values(10);    // parentheses: ten zero-valued elements
    std::iota(values.begin(), values.end(), 1);
    std::vector<int> pair{10, 20};  // braces: two elements, 10 and 20

    int threshold = 4;
    std::vector<int> big;
    std::copy_if(values.begin(), values.end(), std::back_inserter(big),
                 [threshold](int v) { return v > threshold; });  // captured by copy

    const bool positive =
        std::all_of(values.begin(), values.end(), [](int v) { return v > 0; });
    const auto range = std::minmax_element(big.begin(), big.end());

    int sum = 0;
    const std::function<void(int)> add = [&sum](int v) { sum += v; };  // used locally
    for (const auto& v : big) add(v);  // const auto& avoids a copy per element
    std::cout << std::boolalpha << positive << ' ' << *range.first << ' '
              << *range.second << ' ' << sum << ' ' << pair.size() << '\n';
}
```

Producer and consumer with `mutex`, a `condition_variable` waited on with a predicate, and a joined `thread`:

```cpp
#include <condition_variable>
#include <iostream>
#include <mutex>
#include <queue>
#include <thread>

class Channel {
public:
    void push(int v) {
        { std::lock_guard<std::mutex> lock(m_); q_.push(v); }
        cv_.notify_one();
    }
    void close() {
        { std::lock_guard<std::mutex> lock(m_); closed_ = true; }
        cv_.notify_all();
    }
    bool pop(int& out) {
        std::unique_lock<std::mutex> lock(m_);
        cv_.wait(lock, [this] { return closed_ || !q_.empty(); });
        if (q_.empty()) return false;  // closed and drained
        out = q_.front();
        q_.pop();
        return true;
    }

private:
    std::mutex m_;
    std::condition_variable cv_;
    std::queue<int> q_;
    bool closed_ = false;
};

int main() {
    Channel ch;
    long long total = 0;
    std::thread consumer([&ch, &total] {
        for (int v = 0; ch.pop(v);) total += v;
    });
    for (int i = 1; i <= 100; ++i) ch.push(i);
    ch.close();
    consumer.join();  // a joinable thread must be joined before it is destroyed
    std::cout << total << '\n';
}
```

Shared ownership downward, `weak_ptr` upward, and `enable_shared_from_this`:

```cpp
#include <iostream>
#include <memory>
#include <string>
#include <utility>
#include <vector>

class Node : public std::enable_shared_from_this<Node> {
public:
    explicit Node(std::string name) : name_(std::move(name)) {}

    std::shared_ptr<Node> add_child(std::string name) {
        auto child = std::make_shared<Node>(std::move(name));
        child->parent_ = shared_from_this();  // valid: *this is owned by a shared_ptr
        children_.push_back(child);
        return child;
    }

    std::string path() const {
        // lock() yields an owner or an empty pointer
        if (auto p = parent_.lock()) return p->path() + "/" + name_;
        return name_;
    }

private:
    std::string name_;
    std::weak_ptr<Node> parent_;  // weak back-pointer: no ownership cycle
    std::vector<std::shared_ptr<Node>> children_;
};

int main() {
    std::weak_ptr<Node> observer;
    std::shared_ptr<Node> leaf;
    {
        auto root = std::make_shared<Node>("root");
        leaf = root->add_child("etc")->add_child("hosts");
        observer = root;
        std::cout << leaf->path() << ' ' << root.use_count() << '\n';
    }
    std::cout << std::boolalpha << observer.expired() << ' ' << leaf->path() << '\n';
}
```

All four examples were compiled on Compiler Explorer on 2026-11-25 with x86-64 GCC 16.2 and x86-64 Clang 23.1.0 using `-std=c++11 -Wall -Wextra -Wpedantic -Werror`: exit code 0 and empty stderr for each. As an extra check they also compile with x64 MSVC v19.latest using `/std:c++14 /W4 /WX /EHsc /permissive-` (MSVC has no C++11 mode). On 2026-11-30 all four were compiled again at `-O2` on GCC 16.2, Clang 23.1 (with libstdc++ and with `-stdlib=libc++`) and MSVC 19.51 (`/std:c++14`), and run on all of them and under AddressSanitizer and UndefinedBehaviorSanitizer on GCC and Clang: no diagnostics, exit code 0.

## Sources

All retrieved 2026-11-25.

- https://en.cppreference.com/w/cpp/11 (feature list and compiler support tables; same data as /w/cpp/compiler_support/11)
- https://en.cppreference.com/w/cpp/compiler_support and https://en.cppreference.com/w/cpp/feature_test
- https://gcc.gnu.org/projects/cxx-status.html and https://gcc.gnu.org/onlinedocs/libstdc++/manual/status.html
- https://clang.llvm.org/cxx_status.html and https://libcxx.llvm.org/
- https://learn.microsoft.com/en-us/cpp/overview/visual-cpp-language-conformance
- https://learn.microsoft.com/en-us/cpp/build/reference/std-specify-language-standard-version
- https://cmake.org/cmake/help/latest/prop_tgt/CXX_STANDARD.html
- https://timsong-cpp.github.io/cppwp/n3337/depr, /n3337/diff.cpp03, /n4140/diff.cpp11, /n4659/depr, /n4659/diff.cpp14 (working drafts: Annex C and Annex D)
- https://www.open-std.org/jtc1/sc22/wg21/docs/papers/2015/p0001r1.html (`register`)
- https://isocpp.github.io/CppCoreGuidelines/CppCoreGuidelines (C.20, C.21, C.66, C.128, CP.20, CP.42, Enum.3, ES.11, ES.47, ES.56, F.6, F.52, F.53, F.54, R.21, R.22, R.24, T.49)
- cppreference pages under https://en.cppreference.com/w/cpp/: `language/` auto, decltype, constexpr, lambda, list_initialization, template_argument_deduction, reference, noexcept_spec, storage_duration, copy_constructor, copy_assignment, except_spec, string_literal, enum, union, attributes/carries_dependency; `keyword/` auto, export, register; `memory/` auto_ptr, shared_ptr, shared_ptr/make_shared, enable_shared_from_this, gc/declare_reachable; `utility/` move, move_if_noexcept, functional/function, functional/unary_function, functional/bind12; `thread/` async, thread/~thread, condition_variable/wait; `container/` vector/push_back, vector_bool; `io/` c/gets, strstream; `locale/` wstring_convert, codecvt_utf8; `error/` unexpected
- https://godbolt.org/api/compilers/c++ and https://godbolt.org/api/compiler/{g162,clang2310,vcpp_v19_latest_x64}/compile
