# C++14

C++14 is ISO/IEC 14882:2014, published in December 2014. It is a small release that completes C++11: lambdas and `constexpr` lose their main restrictions, functions can deduce their return type, and the library fills gaps such as `std::make_unique`. GCC and Clang select it with `-std=c++14` (`-std=gnu++14` adds GNU extensions; Clang 3.4 and earlier spell it `-std=c++1y`); `gnu++14` is the default of GCC 6.1 through GCC 10. On MSVC `/std:c++14` is the default and the lowest selectable mode, available from Visual Studio 2015 Update 3; a few C++17 features stay enabled under it. In CMake set `CMAKE_CXX_STANDARD 14`, with `CMAKE_CXX_STANDARD_REQUIRED ON` and, if GNU extensions are not wanted, `CMAKE_CXX_EXTENSIONS OFF`.

## Language features

GCC and Clang columns come from each project's status page, MSVC from Microsoft's conformance table; all three agree with the cppreference table. GCC is complete from version 5, Clang from 3.4, MSVC from Visual Studio 2017 (15.0).

| Feature | What it gives you | Feature-test macro | GCC | Clang | MSVC |
|---|---|---|---|---|---|
| Generic lambdas | `auto` parameters make the call operator a template | `__cpp_generic_lambdas` | 4.9 | 3.4 | VS 2015 |
| Lambda init-capture | `[x = expr]` creates a closure member from any expression, including a move | `__cpp_init_captures` | 4.9 (partial from 4.5) | 3.4 | VS 2015 |
| Return type deduction for functions | `auto f() { return ...; }` without a trailing return type | `__cpp_return_type_deduction` | 4.9 (4.8 for an earlier draft) | 3.4 | VS 2015 |
| `decltype(auto)` | Deduction with `decltype` rules, so references and cv-qualifiers are kept | `__cpp_decltype_auto` | 4.9 | 3.3 | VS 2015 |
| Variable templates | `template<class T> constexpr T pi = T(3.14159...);` | `__cpp_variable_templates` | 5 | 3.4 | VS 2015 Update 2 |
| Relaxed `constexpr` | Local variables, loops, branches and mutation in `constexpr` functions; `constexpr` member functions are no longer implicitly `const` | `__cpp_constexpr` (201304) | 5 | 3.4 | VS 2017 15.0 |
| Binary literals | `0b1010` | `__cpp_binary_literals` | 4.9 (GNU extension from 4.3) | 2.9 | VS 2015 |
| Digit separators | `1'000'000`, `0xFF'FF` | none in the standard list; GCC and Clang predefine `__cpp_digit_separators` (compiler-specific) | 4.9 | 3.4 | VS 2015 |
| `[[deprecated]]` | Marks an entity so that uses produce a warning, with an optional message | `__has_cpp_attribute(deprecated)` | 4.9 | 3.4 | VS 2015 |
| Default member initializers in aggregates | A class with default member initializers stays an aggregate | `__cpp_aggregate_nsdmi` | 5 | 3.3 | VS 2017 15.0 |
| Sized deallocation | The global `operator delete(void*, std::size_t)` receives the object size | `__cpp_sized_deallocation` | 5 | 3.4, see note | VS 2015 |
| Contextual conversion wording (N3323) | Wording fix for contextual implicit conversions of class types | none | 4.9 | 3.4 | VS 2013 |
| Allocation elision (N3664) | The implementation may omit or combine the allocations made by new-expressions | none | not applicable | 3.4 | not applicable |

Note on sized deallocation in Clang (compiler-specific): the Clang status page says the program or its standard library must define the sized functions (libstdc++ from 5, libc++ from 3.7) and that `-fno-sized-deallocation` turns the feature off. On Compiler Explorer, x86-64 Clang 18.1 with plain `-std=c++14` does not define `__cpp_sized_deallocation`, while Clang 19.1 and later do.

## Library features

cppreference lists the library macros as provided by `<version>`, a C++20 header. In a C++14 build include the header of the feature first: libstdc++ (GCC 16.2) and libc++ (Clang 23.1) were checked on Compiler Explorer to define `__cpp_lib_make_unique`, `__cpp_lib_exchange_function` and `__cpp_lib_shared_timed_mutex` that way.

| Feature | Header | What it gives you | Feature-test macro (if any) |
|---|---|---|---|
| `std::make_unique` | `<memory>` | Creates a `unique_ptr` without a visible `new`; single objects and arrays of unknown bound | `__cpp_lib_make_unique` |
| `std::shared_timed_mutex`, `std::shared_lock` | `<shared_mutex>` | Reader/writer locking: many shared owners or one exclusive owner | `__cpp_lib_shared_timed_mutex` |
| `std::integer_sequence`, `std::index_sequence`, `std::make_index_sequence` | `<utility>` | Compile-time integer packs, used to expand tuples | `__cpp_lib_integer_sequence` |
| `std::exchange` | `<utility>` | Assigns a new value and returns the old one | `__cpp_lib_exchange_function` |
| `std::quoted` | `<iomanip>` | Writes and reads strings with delimiters and escapes | `__cpp_lib_quoted_string_io` |
| Literal `s` for strings | `<string>` | `"text"s` is a `std::string` | `__cpp_lib_string_udls` |
| Literals `h`, `min`, `s`, `ms`, `us`, `ns` | `<chrono>` | `250ms` is a `std::chrono::milliseconds` | `__cpp_lib_chrono_udls` |
| Literals `i`, `if`, `il` | `<complex>` | Imaginary `std::complex` values | `__cpp_lib_complex_udls` |
| Transparent function objects `std::less<>`, `std::greater<>`, `std::plus<>` and the rest | `<functional>` | Argument types are deduced at the call | `__cpp_lib_transparent_operators` |
| Heterogeneous lookup | `<map>`, `<set>` | `find`, `count`, `lower_bound`, `upper_bound`, `equal_range` accept any type the transparent comparator can compare | `__cpp_lib_generic_associative_lookup` |
| `std::get<T>` on tuples and pairs | `<tuple>`, `<utility>` | Access by type when the type occurs exactly once | `__cpp_lib_tuples_by_type` |
| `_t` aliases: `std::remove_reference_t`, `std::enable_if_t`, `std::decay_t` and the rest | `<type_traits>` | Shorter spelling of `typename trait<T>::type` | `__cpp_lib_transformation_trait_aliases` |
| `std::tuple_element_t` | `<tuple>` | Alias for `tuple_element<I, T>::type` | `__cpp_lib_tuple_element_t` |
| `std::cbegin`, `std::cend`, `std::rbegin`, `std::rend`, `std::crbegin`, `std::crend` | `<iterator>` | Free-function forms that also work on arrays | none |
| `std::make_reverse_iterator` | `<iterator>` | Deduces the `reverse_iterator` type | `__cpp_lib_make_reverse_iterator` |
| Two-range `std::equal`, `std::mismatch`, `std::is_permutation` | `<algorithm>` | Overloads taking both end iterators, so ranges of different length are handled | `__cpp_lib_robust_nonmodifying_seq_ops` |
| `std::is_final` | `<type_traits>` | Detects a `final` class | `__cpp_lib_is_final` |
| `std::is_null_pointer` | `<type_traits>` | Detects `std::nullptr_t`; applied to C++11 as a defect report | `__cpp_lib_is_null_pointer` |
| `std::integral_constant::operator()` | `<type_traits>` | `std::true_type{}()` yields the value | `__cpp_lib_integral_constant_callable` |
| SFINAE-friendly `std::result_of` | `<type_traits>` | No `type` member instead of a hard error for an invalid call | `__cpp_lib_result_of_sfinae` |
| Null forward iterators | `<iterator>` | Value-initialized forward iterators compare equal | `__cpp_lib_null_iterators` |
| `constexpr` additions | `<array>`, `<chrono>`, `<complex>`, `<initializer_list>`, `<tuple>`, `<utility>`, `<functional>` | `std::move`, `std::forward`, `std::get` and other existing functions became `constexpr` | none |

## Deprecated and removed

- Removed: `std::gets` (deprecated in C++11). Use `std::fgets`.
- Deprecated: `std::random_shuffle`, both forms. Removed in C++17; use `std::shuffle` with an engine from `<random>`.
- Changed: a `constexpr` non-static member function is no longer implicitly `const`. A C++11 class that declared a `constexpr` and a non-`const` overload of the same function may stop compiling.
- Changed: `'` inside a preprocessing number is a digit separator. A macro argument such as `1'2,3'4` is split differently than in C++11.
- Changed: a program that declares its own `operator delete(void*, std::size_t)` at global scope as a placement form now collides with the predefined sized deallocation function.
- Nothing else was added to the deprecated list (Annex D) in C++14. Everything deprecated in C++11 remained deprecated: `std::auto_ptr`, the old function adaptors and binders, dynamic exception specifications and `register` were removed only in C++17.

## Use it well

- Create owners with `std::make_unique` and `std::make_shared` instead of `new`. No raw owning pointer exists at any point, which also closes the pre-C++17 leak in calls like `f(std::shared_ptr<T>(new T), g())` when `g` throws.
- Use an init-capture to move an object into a closure: `[p = std::move(p)]`. The closure becomes move-only, so it cannot be stored in a `std::function`, which requires a copyable target.
- Remember that a generic lambda is a template. Each distinct argument type instantiates the call operator again, and a capture-less generic lambda still converts to a matching function pointer.
- Give all `return` statements of a deduced-return function the same type. `return 1;` next to `return 2.0;` is an error, and a braced list cannot be deduced at all.
- Do not plan on return type deduction for virtual functions, and keep redeclarations identical. Virtual functions cannot use it, and a redeclaration must repeat the same placeholder (`auto` or `decltype(auto)`), not the deduced type.
- Plain `auto` as a return type follows template argument deduction, so it returns by value even when the `return` expression is a reference. Use `decltype(auto)` when a wrapper must pass a reference through.
- With `decltype(auto)`, never parenthesize a returned local. `return x;` gives the declared type of `x`; `return (x);` gives `T&` and a dangling reference.
- Move loops into `constexpr` functions instead of recursion, but keep the C++11 single-`return` form if the code must also build as C++11. `__cpp_constexpr >= 201304` tells the two apart.
- Take readers through `std::shared_lock` and writers through `std::unique_lock` or `std::lock_guard` on a `std::shared_timed_mutex`. `std::shared_mutex` without timed operations only arrives in C++17.
- Declare ordered containers with a transparent comparator (`std::set<std::string, std::less<>>`) when lookups use another key type. The heterogeneous overloads exist only if the comparator has an `is_transparent` member; otherwise a temporary key object is built for every lookup.
- Use `std::exchange` in move constructors and move assignment. It reads the old value and resets the source in one expression, for example `ptr_(std::exchange(other.ptr_, nullptr))`.
- Bring literal suffixes in with `using namespace std::literals;` (or a narrower inline namespace) inside a function or source file. `10s` is ten seconds, while `"10"s` is a `std::string`.
- Add a message to `[[deprecated("use X")]]`. Compilers normally include it in the warning; code built with warnings as errors will fail on every use, so migrate callers first.
- Test `__cpp_sized_deallocation` instead of assuming that the sized global `operator delete` is called. Whether it is used depends on the compiler, its version and its flags (see the Clang note above).
- On MSVC, do not expect `/std:c++14` to reject all later features. Microsoft documents that some C++17 features remain enabled in that mode, and `__cplusplus` stays `199711L` unless `/Zc:__cplusplus` is given; check `_MSVC_LANG`.

## Examples

A generic lambda as a comparator, and an init-capture that moves a `unique_ptr` made with `make_unique`:

```cpp
#include <algorithm>
#include <iostream>
#include <memory>
#include <string>
#include <utility>
#include <vector>

struct Job {
    std::string name;
    int priority;
};

int main() {
    std::vector<Job> jobs{{"compile", 2}, {"link", 1}, {"test", 3}};

    // Generic lambda: one comparator for any type with a priority member.
    const auto by_priority = [](const auto& a, const auto& b) {
        return a.priority < b.priority;
    };
    std::sort(jobs.begin(), jobs.end(), by_priority);

    // Init-capture moves a move-only object into the closure.
    auto log = std::make_unique<std::vector<std::string>>();
    auto record = [log = std::move(log)](const Job& j) {
        log->push_back(j.name);
        return log->size();
    };

    std::size_t recorded = 0;
    for (const auto& j : jobs) recorded = record(j);
    std::cout << jobs.front().name << ' ' << recorded << ' ' << (log == nullptr) << '\n';
}
```

Relaxed `constexpr`, binary literals with digit separators, a variable template, `auto` and `decltype(auto)` return types:

```cpp
#include <cstdint>
#include <iostream>
#include <type_traits>
#include <utility>
#include <vector>

// Relaxed constexpr: local variables and loops are allowed.
constexpr std::uint32_t popcount(std::uint32_t v) {
    std::uint32_t n = 0;
    while (v != 0) {
        n += v & 1u;
        v >>= 1;
    }
    return n;
}
static_assert(popcount(0b1011'0001u) == 4, "binary literal with digit separators");

// Variable template.
template <typename T>
constexpr T kilo = T(1'000);

// Return type deduction: every return statement must deduce the same type.
template <typename T, typename U>
auto scaled(T value, U factor) {
    return value * factor;
}

// decltype(auto) keeps the exact type of the call, including a reference.
template <typename Container>
decltype(auto) first_of(Container&& c) {
    return std::forward<Container>(c).front();
}

int main() {
    std::vector<int> v{3, 4, 5};
    static_assert(std::is_same<decltype(first_of(v)), int&>::value, "reference kept");
    static_assert(std::is_same<decltype(scaled(2, 1.5)), double>::value, "by value");

    first_of(v) = 30;  // writes through the returned reference
    std::cout << v.front() << ' ' << scaled(kilo<int>, 2) << ' ' << kilo<double> << ' '
              << popcount(0xFFu) << '\n';
}
```

Reader/writer locking with `shared_timed_mutex`, `shared_lock` and `unique_lock`:

```cpp
#include <iostream>
#include <map>
#include <mutex>
#include <shared_mutex>
#include <string>
#include <thread>
#include <utility>
#include <vector>

class Registry {
public:
    void set(const std::string& key, int value) {
        std::unique_lock<std::shared_timed_mutex> lock(m_);  // one writer
        data_[key] = value;
    }
    int get(const std::string& key) const {
        std::shared_lock<std::shared_timed_mutex> lock(m_);  // many readers
        const auto it = data_.find(key);
        return it == data_.end() ? 0 : it->second;
    }

private:
    mutable std::shared_timed_mutex m_;
    std::map<std::string, int> data_;
};

int main() {
    Registry reg;
    reg.set("answer", 41);

    std::vector<int> seen(4, 0);
    std::vector<std::thread> readers;
    for (std::size_t i = 0; i < seen.size(); ++i)
        readers.emplace_back([&reg, &seen, i] { seen[i] = reg.get("answer"); });
    std::thread writer([&reg] { reg.set("answer", 42); });

    for (auto& t : readers) t.join();
    writer.join();

    bool plausible = true;
    for (int v : seen) plausible = plausible && (v == 41 || v == 42);
    std::cout << reg.get("answer") << ' ' << std::boolalpha << plausible << '\n';
}
```

`std::exchange` in move operations, heterogeneous lookup with `std::less<>`, string and chrono literals, `std::quoted`:

```cpp
#include <chrono>
#include <functional>
#include <iomanip>
#include <iostream>
#include <set>
#include <sstream>
#include <string>
#include <utility>

class Handle {
public:
    explicit Handle(int fd) noexcept : fd_(fd) {}
    // std::exchange reads the old value and resets the source in one expression.
    // Declaring the move operations makes the class move-only.
    Handle(Handle&& other) noexcept : fd_(std::exchange(other.fd_, -1)) {}
    Handle& operator=(Handle&& other) noexcept {
        fd_ = std::exchange(other.fd_, -1);
        return *this;
    }
    int get() const noexcept { return fd_; }

private:
    int fd_;
};

int main() {
    using namespace std::literals;  // operator""s for string and for seconds, ms, ...

    // std::less<> is transparent: find() compares the literal with the keys directly.
    std::set<std::string, std::less<>> names{"ada"s, "grace"s, "linus"s};
    const bool found = names.find("grace") != names.end();

    const auto timeout = 1500ms + 2s;  // std::chrono::milliseconds
    const auto whole = std::chrono::duration_cast<std::chrono::seconds>(timeout);

    std::stringstream io;
    io << std::quoted("two words"s);  // writes "two words" with the quotes
    std::string round_trip;
    io >> std::quoted(round_trip);    // reads the quoted text back as one string

    Handle a(7);
    Handle b(std::move(a));
    std::cout << std::boolalpha << found << ' ' << timeout.count() << ' ' << whole.count()
              << ' ' << round_trip << ' ' << a.get() << ' ' << b.get() << '\n';
}
```

`index_sequence` to call a function with a tuple, `std::get` by type, an aggregate with default member initializers, `[[deprecated]]`:

```cpp
#include <cstddef>
#include <iostream>
#include <string>
#include <tuple>
#include <type_traits>
#include <utility>

// Expands a tuple into a call: index_sequence supplies 0, 1, ..., N-1 as a pack.
template <typename F, typename Tuple, std::size_t... I>
decltype(auto) call_with_impl(F&& f, Tuple&& t, std::index_sequence<I...>) {
    return std::forward<F>(f)(std::get<I>(std::forward<Tuple>(t))...);
}

template <typename F, typename Tuple>
decltype(auto) call_with(F&& f, Tuple&& t) {
    using Size = std::tuple_size<std::decay_t<Tuple>>;
    return call_with_impl(std::forward<F>(f), std::forward<Tuple>(t),
                          std::make_index_sequence<Size::value>{});
}

struct Config {
    std::string host = "localhost";  // default member initializers ...
    int port = 8080;
    bool tls = false;
};

[[deprecated("use call_with")]] inline int legacy_sum(int a, int b) { return a + b; }

int main() {
    const auto args = std::make_tuple(std::string("id"), 7, 2.5);
    const auto text = call_with(
        [](const std::string& s, int n, double d) {
            return s + ":" + std::to_string(n) + ":" + std::to_string(d > 2.0);
        },
        args);

    const int count = std::get<int>(args);  // get by type: the type must occur once
    Config c{"example.org", 443};           // ... and the class is still an aggregate
    std::cout << text << ' ' << count << ' ' << c.host << ' ' << c.port << ' '
              << std::boolalpha << c.tls << '\n';
}
```

All five examples were compiled on Compiler Explorer on 2026-11-25 with x86-64 GCC 16.2 and x86-64 Clang 23.1.0 using `-std=c++14 -Wall -Wextra -Wpedantic -Werror`: exit code 0 and empty stderr for each. As an extra check they also compile with x64 MSVC v19.latest using `/std:c++14 /W4 /WX /EHsc /permissive-`. On 2026-11-30 all five were compiled again at `-O2` on GCC 16.2, Clang 23.1 (with libstdc++ and with `-stdlib=libc++`) and MSVC 19.51, and run on all of them and under AddressSanitizer and UndefinedBehaviorSanitizer on GCC and Clang: no diagnostics, exit code 0.

## Sources

All retrieved 2026-11-25.

- https://en.cppreference.com/w/cpp/14 (feature list and compiler support tables; same data as /w/cpp/compiler_support/14)
- https://en.cppreference.com/w/cpp/compiler_support and https://en.cppreference.com/w/cpp/feature_test
- https://gcc.gnu.org/projects/cxx-status.html and https://gcc.gnu.org/onlinedocs/libstdc++/manual/status.html
- https://clang.llvm.org/cxx_status.html and https://libcxx.llvm.org/
- https://learn.microsoft.com/en-us/cpp/overview/visual-cpp-language-conformance
- https://learn.microsoft.com/en-us/cpp/build/reference/std-specify-language-standard-version
- https://cmake.org/cmake/help/latest/prop_tgt/CXX_STANDARD.html
- https://timsong-cpp.github.io/cppwp/n4140/depr, /n4140/diff.cpp11, /n4659/diff.cpp14 (working drafts: Annex C and Annex D); https://www.open-std.org/jtc1/sc22/wg21/docs/papers/2013/n3657.htm (heterogeneous lookup members)
- https://isocpp.github.io/CppCoreGuidelines/CppCoreGuidelines (R.22, R.23)
- cppreference pages under https://en.cppreference.com/w/cpp/: `language/` lambda, function, auto, decltype, constexpr, integer_literal, variable_template, aggregate_initialization, attributes/deprecated; `memory/` unique_ptr/make_unique, shared_ptr/make_shared, new/operator_delete; `thread/` shared_timed_mutex, shared_lock; `utility/` integer_sequence, exchange, tuple/get, functional/less_void, functional/function; `container/map/find`; `io/` manip/quoted, c/gets; `algorithm/` random_shuffle, equal; `iterator/` begin, rbegin, make_reverse_iterator; `string/basic_string/operator""s`; `chrono/operator""h`, `chrono/operator""s`; `numeric/complex/operator""i`; `types/` remove_reference, is_final, is_null_pointer, result_of; `named_req/ForwardIterator`; `header/shared_mutex`
- https://godbolt.org/api/compilers/c++ and https://godbolt.org/api/compiler/{g162,clang2310,clang1810,clang1910,vcpp_v19_latest_x64}/compile
