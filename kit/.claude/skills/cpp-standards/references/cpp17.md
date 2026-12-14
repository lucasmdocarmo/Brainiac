# C++17

C++17 is ISO/IEC 14882:2017, published in December 2017. It folded the Filesystem, Library Fundamentals and Parallelism technical specifications and the mathematical special functions into the standard, and added language features that shorten everyday code (structured bindings, `if constexpr`, class template argument deduction, guaranteed copy elision). Select it with `-std=c++17` on GCC and Clang (`-std=gnu++17` adds GNU extensions; Clang 4 and earlier spell it `-std=c++1z`), with `/std:c++17` on MSVC (available from Visual Studio 2017 version 15.3), and in CMake with `set(CMAKE_CXX_STANDARD 17)` (the value `17` is accepted from CMake 3.8). GCC 11 to 15 and Clang 16 and later compile as C++17 by default; GCC 16 defaults to C++20 and MSVC defaults to `/std:c++14`. `__cplusplus` is `201703L`, but MSVC only reports it when `/Zc:__cplusplus` is also given.

## Language features

Compiler columns show the first release with the feature. GCC and Clang values come from the cppreference C++17 support table and were checked against each vendor's status page; the MSVC column is the Visual Studio release from Microsoft's conformance table. "—" in the macro column means the cppreference feature-test table lists no macro. Clang 5 and later implement the whole C++17 language; GCC states that the C++17 ABI was not stable before GCC 9.

| Feature | What it gives you | Feature-test macro | GCC | Clang | MSVC |
|---|---|---|---|---|---|
| Structured bindings | Name the elements of an array, a tuple-like object or a struct with public members in one declaration | `__cpp_structured_bindings` (201606L) | 7 | 4 | VS 2017 15.3 |
| `if` / `switch` with initializer | Declare a variable scoped to the statement, before the condition | — | 7 | 3.9 | VS 2017 15.3 |
| `if constexpr` | Compile-time branch; the untaken branch of a template is not instantiated | `__cpp_if_constexpr` (201606L) | 7 | 3.9 | VS 2017 15.3 |
| Inline variables | Define a variable in a header with one definition program-wide | `__cpp_inline_variables` (201606L) | 7 | 3.9 | VS 2017 15.5 |
| Class template argument deduction (CTAD) and deduction guides | Omit template arguments when constructing (`std::pair p(1, 2.0)`); guides customize the deduction | `__cpp_deduction_guides` (201703L) | 7 (P0512R0 fixes: 8) | 5 | VS 2017 15.7 |
| Fold expressions | Reduce a parameter pack over an operator: `(args + ...)` | `__cpp_fold_expressions` (201603L) | 6 | 3.6 (empty-pack rules: 3.9) | VS 2017 15.5 |
| Guaranteed copy elision | A prvalue initializes its target directly; no copy or move constructor is needed | `__cpp_guaranteed_copy_elision` (201606L) | 7 | 4 | VS 2017 15.6 |
| `constexpr` lambdas | Lambdas can be called in constant expressions | `__cpp_constexpr` (201603L) | 7 | 5 | VS 2017 15.3 |
| Lambda capture of `*this` | Capture a copy of the enclosing object instead of the pointer | `__cpp_capture_star_this` (201603L) | 7 | 3.9 | VS 2017 15.3 |
| Nested namespace definition | `namespace a::b { }` | — (GCC documents `__cpp_nested_namespace_definitions`) | 6 | 3.6 | VS 2015 Update 3 |
| `[[nodiscard]]` | Asks the compiler to warn when a return value is ignored | `__has_cpp_attribute(nodiscard)` (201603L) | 7 | 3.9 | VS 2017 15.3 |
| `[[maybe_unused]]` | Silences unused-entity warnings on purpose | `__has_cpp_attribute(maybe_unused)` (201603L) | 7 | 3.9 | VS 2017 15.3 |
| `[[fallthrough]]` | Marks an intended fall through between `case` labels | `__has_cpp_attribute(fallthrough)` (201603L) | 7 | 3.9 | VS 2017 15.0 |
| `auto` non-type template parameters | `template <auto N>` deduces the type of the constant argument | `__cpp_nontype_template_parameter_auto` (201606L) | 7 | 4 | VS 2017 15.7 |
| `__has_include` | Preprocessor test for the presence of a header | — | 5 | all versions | VS 2017 15.3 |
| Hexadecimal floating-point literals | `0x1.8p3` style literals with exact binary values | `__cpp_hex_float` (201603L) | 3.0 | all versions | VS 2017 15.5 (Microsoft table; cppreference lists 15.3) |
| `u8` character literals | `u8'a'`, type `char` in C++17 (becomes `char8_t` in C++20) | — | 6 | 3.6 | VS 2015 |
| Over-aligned `new` | `new` honors `alignas` beyond the default alignment via `std::align_val_t` overloads | `__cpp_aligned_new` (201606L) | 7 | 4 | VS 2017 15.5 |
| Stricter expression evaluation order | Fixed order for `a.b`, `a[b]`, `a << b`, assignment and others | — | 7 | 4 | VS 2017 15.7 |
| `noexcept` in the function type | `void() noexcept` and `void()` are distinct types | `__cpp_noexcept_function_type` (201510L) | 7 | 4 | VS 2017 15.5 |
| `static_assert` without message | `static_assert(cond);` | `__cpp_static_assert` (201411L) | 6 | 3.5 (Clang page; cppreference lists 2.5) | VS 2017 15.0 |
| Aggregates with base classes | Brace-initialize a struct that has public bases | `__cpp_aggregate_bases` (201603L) | 7 | 3.9 | VS 2017 15.7 |
| Pack expansion in `using` declarations | `using Bases::operator()...;` | `__cpp_variadic_using` (201611L) | 7 | 4 | VS 2017 15.7 |
| Range-`for` with a different end type | `begin` and `end` may return different types (sentinels) | `__cpp_range_based_for` (201603L) | 6 | 3.9 | VS 2017 15.0 |
| Direct-list-initialization of enums | `std::byte b{42};` for enums with a fixed underlying type | — | 7 | 3.9 | VS 2017 15.3 |
| Attribute namespace `using` | `[[using gnu: pure, const]]` | — | 7 | 3.9 | VS 2017 15.3 |
| Trigraphs removed | `??=` and friends are no longer replaced | — | 5 | 3.5 | VS 2010 (per Microsoft table) |
| `register` removed | The keyword stays reserved but has no meaning | — | 7 | 3.8 | VS 2017 15.3 |
| `++` on `bool` removed | `b++` no longer compiles | — | 7 | 3.8 | VS 2017 15.3 |
| Dynamic exception specifications removed | `throw(X)` lists are ill-formed; use `noexcept` | — | 7 | 4 | VS 2017 15.5 |

## Library features

| Feature | Header | What it gives you | Feature-test macro |
|---|---|---|---|
| `std::optional` | `<optional>` | A value that may be absent, stored in place | `__cpp_lib_optional` (201606L) |
| `std::variant`, `std::visit` | `<variant>` | Type-safe union with visitation | `__cpp_lib_variant` (201606L) |
| `std::any` | `<any>` | Holder for a single value of any copy-constructible type | `__cpp_lib_any` (201606L) |
| `std::string_view` | `<string_view>` | Non-owning read-only view of a character sequence | `__cpp_lib_string_view` (201606L) |
| Filesystem library | `<filesystem>` | Paths, directory iteration, file status and operations | `__cpp_lib_filesystem` (201703L) |
| Parallel algorithms, execution policies | `<execution>`, `<algorithm>`, `<numeric>` | Overloads taking `seq`, `par`, `par_unseq` | `__cpp_lib_execution`, `__cpp_lib_parallel_algorithm` (201603L) |
| `std::byte` | `<cstddef>` | Byte type that is neither a character nor an arithmetic type | `__cpp_lib_byte` (201603L) |
| `std::from_chars`, `std::to_chars` | `<charconv>` | Locale-independent, non-allocating number parsing and formatting | `__cpp_lib_to_chars` (201611L) |
| Polymorphic memory resources (PMR) | `<memory_resource>` | `std::pmr` allocators and containers that take their memory source at run time | `__cpp_lib_memory_resource` (201603L) |
| `std::scoped_lock` | `<mutex>` | RAII lock for any number of mutexes with deadlock avoidance | `__cpp_lib_scoped_lock` (201703L) |
| `std::shared_mutex` | `<shared_mutex>` | Reader/writer mutex without timed operations | `__cpp_lib_shared_mutex` (201505L) |
| `std::invoke` | `<functional>` | Uniform call of functions, member pointers and function objects | `__cpp_lib_invoke` (201411L) |
| `std::apply`, `std::make_from_tuple` | `<tuple>` | Call a function or construct an object from tuple elements | `__cpp_lib_apply` (201603L), `__cpp_lib_make_from_tuple` (201606L) |
| `std::not_fn` | `<functional>` | Negating wrapper for any callable | `__cpp_lib_not_fn` (201603L) |
| `std::clamp` | `<algorithm>` | Limit a value to a closed range | `__cpp_lib_clamp` (201603L) |
| `std::gcd`, `std::lcm` | `<numeric>` | Greatest common divisor and least common multiple | `__cpp_lib_gcd_lcm` (201606L) |
| `std::reduce`, `std::transform_reduce`, `inclusive_scan`, `exclusive_scan` | `<numeric>` | Sums and prefix sums that may be regrouped, so they can run in parallel | `__cpp_lib_parallel_algorithm` (201603L) |
| `std::sample` | `<algorithm>` | Pick n elements at random from a sequence | `__cpp_lib_sample` (201603L) |
| Searchers (`boyer_moore_searcher`, ...) | `<functional>` | Pattern-search strategies usable with `std::search` | `__cpp_lib_boyer_moore_searcher` (201603L) |
| `try_emplace`, `insert_or_assign` | `<map>`, `<unordered_map>` | Insert without disturbing arguments on a duplicate key; insert-or-overwrite | `__cpp_lib_map_try_emplace`, `__cpp_lib_unordered_map_try_emplace` (201411L) |
| Node handles: `extract`, `merge` | associative and unordered container headers | Move nodes between containers, or change a key, without reallocating the element | `__cpp_lib_node_extract` (201606L) |
| `emplace_back` / `emplace_front` return a reference | sequence container headers | The new element is returned instead of `void` | — |
| `std::size`, `std::empty`, `std::data` | `<iterator>` and container headers | Free functions that also work on arrays | `__cpp_lib_nonmember_container_access` (201411L) |
| `std::as_const` | `<utility>` | Get a `const` reference to an lvalue | `__cpp_lib_as_const` (201510L) |
| `std::void_t` | `<type_traits>` | Maps any well-formed types to `void` for detection idioms | `__cpp_lib_void_t` (201411L) |
| `std::conjunction`, `disjunction`, `negation` | `<type_traits>` | Logical combination of type traits | `__cpp_lib_logical_traits` (201510L) |
| `_v` variable templates | `<type_traits>` | `std::is_integral_v<T>` instead of `::value` | `__cpp_lib_type_trait_variable_templates` (201510L) |
| `std::bool_constant` | `<type_traits>` | Alias for `integral_constant<bool, B>` | `__cpp_lib_bool_constant` (201505L) |
| `std::is_invocable`, `std::invoke_result` | `<type_traits>` | Query whether and with what result a callable can be invoked | `__cpp_lib_is_invocable` (201703L) |
| `std::launder` | `<new>` | Obtain a usable pointer to an object created in reused storage | `__cpp_lib_launder` (201606L) |
| `hardware_destructive_interference_size`, `hardware_constructive_interference_size` | `<new>` | Compile-time offsets for avoiding or encouraging cache-line sharing | `__cpp_lib_hardware_interference_size` (201703L) |
| `std::uncaught_exceptions` | `<exception>` | Number of exceptions currently in flight | `__cpp_lib_uncaught_exceptions` (201411L) |
| Mathematical special functions | `<cmath>` | Bessel, Legendre, elliptic integrals, zeta and related functions | `__cpp_lib_math_special_functions` (201603L) |
| `std::shared_ptr<T[]>` | `<memory>` | Shared ownership of arrays with `operator[]` | `__cpp_lib_shared_ptr_arrays` (201611L) |
| `weak_from_this` | `<memory>` | `weak_ptr` to `*this` from `enable_shared_from_this` | `__cpp_lib_enable_shared_from_this` (201603L) |

Library availability that differs by implementation (cppreference and vendor status pages):

- Parallel algorithms: libstdc++ from GCC 9; its manual says they depend on Intel TBB 2018 or later and need `-ltbb` once `<execution>` is included. Where the TBB headers are not installed, GCC 10 and later select a serial backend (`_PSTL_PAR_BACKEND_SERIAL`), so `std::execution::par` compiles and runs sequentially, while GCC 9.1 does not compile (both checked on Compiler Explorer, which has no TBB). libc++ lists them as in progress (partial from LLVM 17; libc++ 23 provides them only with `-fexperimental-library`); MSVC STL from VS 2017 15.7.
- Floating-point `from_chars`/`to_chars`: libstdc++ from GCC 11; libc++ has `to_chars` from LLVM 14 and `from_chars` (float, double) from LLVM 20; MSVC completed them between VS 2017 15.8 and VS 2019 16.4.
- `<memory_resource>`: libstdc++ GCC 9.1, libc++ LLVM 16, MSVC VS 2017 15.6. `<filesystem>`: GCC 8, LLVM 7, VS 2017 15.7.
- Mathematical special functions: libstdc++ GCC 7, MSVC VS 2017 15.7; libc++ lists them as in progress.
- `hardware_*_interference_size`: libstdc++ GCC 12.1, libc++ LLVM 19, MSVC VS 2017 15.3. The value is not fixed: GCC derives it from the `-mtune` target, and GCC 16.2 warns (`-Winterference-size`, on by default) when a header uses it, because a layout that depends on it can change with compiler version and flags. Keep it out of an ABI; where a layout must be stable, use a constant of your own.

## Deprecated and removed

Removed in C++17 (all were deprecated earlier):

- `std::auto_ptr` (deprecated in C++11); use `std::unique_ptr`.
- `std::random_shuffle` (deprecated in C++14); use `std::shuffle`.
- `std::unary_function`, `std::binary_function`, `std::bind1st`, `std::bind2nd`, `std::ptr_fun`, `std::mem_fun`, `std::mem_fun_ref` (deprecated in C++11); use lambdas, `std::bind`, `std::mem_fn`.
- `std::unexpected`, `std::set_unexpected` (deprecated in C++11), together with dynamic exception specifications.
- The old iostream aliases in `std::ios_base` such as `io_state`, `open_mode`, `streampos`.
- Language: trigraphs, the `register` storage class, `++` on `bool`, dynamic exception specifications.

Deprecated in C++17, with the later removal where confirmed:

| Entity | Removed in |
|---|---|
| `std::result_of`, `std::result_of_t` (use `std::invoke_result`) | C++20 |
| `std::is_literal_type` | C++20 |
| `std::shared_ptr::unique` | C++20 |
| `std::uncaught_exception` (use `std::uncaught_exceptions`) | C++20 |
| `std::raw_storage_iterator`, `std::get_temporary_buffer` | C++20 |
| `std::not1`, `std::not2` (use `std::not_fn`) | C++20 |
| `std::allocator<void>` and the `std::allocator` members `pointer`, `reference`, `construct`, `destroy`, ... | C++20 |
| `<ccomplex>`, `<ctgmath>` | C++20 |
| `<codecvt>`, `std::wstring_convert` | C++26 |
| `std::iterator` base class | still deprecated, not removed |

## Use it well

- Keep the referenced characters alive for as long as a `std::string_view` is used. It does not own its data, so a view of a temporary `std::string` dangles as soon as the full expression ends.
- Do not pass `string_view::data()` to an API that expects a C string. The buffer is not required to be null-terminated, for example after `remove_suffix` or `substr`.
- Write `auto&` or `const auto&` in a structured binding unless a copy is intended. `auto [a, b] = obj;` first copies `obj` into a hidden variable and the names refer to that copy.
- Do not reach for `std::optional<T&>`: `optional` cannot hold references in this standard, so use a pointer for an optional non-owning reference.
- Remember that a `std::variant` can end up `valueless_by_exception()` when changing the alternative throws; in that state `std::get` and `std::visit` throw `std::bad_variant_access`. A variant cannot hold references, arrays or `void`.
- Check what CTAD deduces when the argument is already the same template. `std::vector v2{v1};` copies `v1` because the copy deduction candidate is preferred, while `std::vector v3{v1, v2};` builds a vector of vectors.
- Put `[[nodiscard]]` on functions whose result reports an error or owns a resource. The standard only encourages a warning, and a cast to `void` silences it, so it is a safety net and not an enforcement tool.
- Use `if constexpr` inside templates only when the goal is to skip instantiation. Outside a template the discarded branch is still fully checked, so it does not replace `#if`.
- Treat a parallel execution policy as a contract. An exception escaping an element access function calls `std::terminate`, data races and deadlocks are the caller's responsibility, and with `par_unseq` the callable must not call a standard library function that synchronizes with another call, such as locking a mutex (memory allocation and deallocation are exempt from that rule: [algorithms.parallel.exec] paragraph 5 in N4659).
- Make a `std::pmr` memory resource outlive everything allocated from it, and do not assign or swap PMR containers that use different resources without thinking: `polymorphic_allocator` does not propagate, so move assignment can throw, and swapping with unequal allocators is undefined behavior.
- Do not share a `monotonic_buffer_resource` between threads; it is documented as not thread-safe, and it only gives memory back when it is destroyed.
- Validate both fields returned by `std::from_chars`. It never throws and ignores the locale, but it also rejects leading whitespace, a leading `+` and the `0x` prefix, and a match can stop before the end of the input.
- Assume the file system changes under you. A file system race between threads or processes is undefined behavior for `<filesystem>` calls, so avoid check-then-use sequences and handle errors from the operation itself (the `std::error_code` overloads keep that explicit).
- Rely on guaranteed copy elision only for prvalues such as `return T{...};`. Returning a named local (NRVO) is still an optional optimization, so the type must remain movable or copyable there.
- Do not depend on the order in which function arguments are evaluated. C++17 fixed the order for member access, subscripts, shifts and assignment (right operand first), but argument initializations are still indeterminately sequenced.
- Define shared constants in headers as `inline constexpr`. A namespace-scope `inline` variable has one definition across translation units, and `static constexpr` data members are implicitly inline.
- Prefer `try_emplace` over `emplace` or `insert` for maps with move-only or expensive values. It leaves its arguments untouched when the key already exists.
- Lock several mutexes with one `std::scoped_lock`, which applies a deadlock-avoidance algorithm, and always give the lock object a name (Core Guidelines CP.21 and CP.44); an unnamed temporary unlocks immediately.
- Use `std::byte` for raw storage. It supports only bitwise and shift operations and comparisons, which prevents accidental arithmetic on memory bytes.
- Guard uses of late-arriving library pieces with their feature-test macro or `__has_include`. `<charconv>` floating point, `<execution>`, `<memory_resource>`, the special math functions and the interference-size constants reached the three standard libraries years apart (see the list above).

## Examples

All examples were compiled on 2026-11-25 through the Compiler Explorer API with GCC 16.2 and Clang 22.1.0 (`-std=c++17 -Wall -Wextra -Wpedantic -Werror`) and with MSVC 19.44 (VS 2022 17.14) and MSVC 19.51 (VS 18.6) (`/std:c++17 /W4 /WX /permissive- /EHsc`): exit code 0 and no diagnostics on all four. The GCC builds were also linked and run. On 2026-11-30 all six were compiled again at `-O2` on GCC 16.2, Clang 23.1 (with libstdc++ and with `-stdlib=libc++`) and MSVC 19.51, and run on all of them and under AddressSanitizer and UndefinedBehaviorSanitizer on GCC and Clang: no diagnostics, exit code 0.

Structured bindings with an `if` initializer and `try_emplace`:

```cpp
#include <iostream>
#include <map>
#include <string>
#include <string_view>

int main() {
    std::map<std::string, int> stock;
    for (std::string_view item : {"bolt", "nut", "bolt", "washer", "bolt"}) {
        // try_emplace only builds the mapped value when the key is new.
        if (auto [pos, inserted] = stock.try_emplace(std::string{item}, 1); !inserted) {
            ++pos->second;
        }
    }
    stock.insert_or_assign("nut", 40);

    for (const auto& [name, count] : stock) {  // const auto&: no copy of each pair
        std::cout << name << ": " << count << '\n';
    }
}
```

Non-throwing number parsing with `from_chars`, returned through `optional`:

```cpp
#include <charconv>
#include <iostream>
#include <optional>
#include <string_view>
#include <system_error>

[[nodiscard]] std::optional<int> parse_port(std::string_view text) noexcept {
    int value = 0;
    const char* const last = text.data() + text.size();
    const auto [ptr, ec] = std::from_chars(text.data(), last, value);
    if (ec != std::errc{} || ptr != last || value < 1 || value > 65535) {
        return std::nullopt;  // reject partial matches such as "80x"
    }
    return value;
}

int main() {
    for (std::string_view candidate : {"8080", "80x", "", "70000"}) {
        if (const auto port = parse_port(candidate); port) {
            std::cout << '"' << candidate << "\" -> " << *port << '\n';
        } else {
            std::cout << '"' << candidate << "\" is not a port\n";
        }
    }
}
```

`variant` with `visit`, an overload set built by a deduction guide, and `if constexpr`:

```cpp
#include <iostream>
#include <string>
#include <type_traits>
#include <variant>
#include <vector>

template <class... Fs>
struct overloaded : Fs... {
    using Fs::operator()...;
};
template <class... Fs>
overloaded(Fs...) -> overloaded<Fs...>;  // deduction guide (not needed from C++20 on)

using Value = std::variant<int, double, std::string>;

template <class T>
std::string to_text(const T& value) {
    if constexpr (std::is_arithmetic_v<T>) {
        return std::to_string(value);
    } else {
        return '"' + value + '"';  // only instantiated for std::string
    }
}

int main() {
    const std::vector<Value> row{42, 2.5, std::string{"label"}};
    for (const Value& cell : row) {
        std::cout << std::visit([](const auto& v) { return to_text(v); }, cell) << ' ';
        std::visit(overloaded{
                       [](int) { std::cout << "(int)\n"; },
                       [](double) { std::cout << "(double)\n"; },
                       [](const std::string&) { std::cout << "(string)\n"; },
                   },
                   cell);
    }
}
```

Fold expressions, inline variables, `auto` template parameters, `constexpr` lambdas and CTAD:

```cpp
#include <algorithm>
#include <array>
#include <iostream>
#include <numeric>
#include <tuple>
#include <type_traits>

inline constexpr int max_percent = 100;  // safe to define in a header: one object program-wide

template <class... Ts>
constexpr auto sum(Ts... values) {
    return (values + ... + 0);  // binary fold, well-formed for an empty pack
}

template <class... Ts>
inline constexpr bool all_integral = (std::is_integral_v<Ts> && ...);

template <auto N>
struct constant {
    static constexpr auto value = N;
};

int main() {
    static_assert(sum(1, 2, 3) == 6);
    static_assert(all_integral<int, long, char>);
    static_assert(constant<42>::value == 42);

    constexpr auto square = [](int x) { return x * x; };
    static_assert(square(7) == 49);

    std::array readings{120, -5, 64, 250};  // CTAD: std::array<int, 4>
    const std::tuple limits{0, max_percent};
    for (int& r : readings) {
        r = std::clamp(r, std::get<0>(limits), std::get<1>(limits));
    }
    std::cout << std::reduce(readings.begin(), readings.end()) << ' '
              << std::gcd(readings[0], readings[2]) << ' '
              << std::apply([](int lo, int hi) { return hi - lo; }, limits) << '\n';
}
```

Walking a directory tree with the `error_code` overloads of `<filesystem>`:

```cpp
#include <cstdint>
#include <filesystem>
#include <iostream>
#include <system_error>

namespace fs = std::filesystem;

// Uses the error_code overloads throughout: entries can vanish while we walk.
std::uintmax_t tree_size(const fs::path& root, std::error_code& ec) {
    std::uintmax_t total = 0;
    fs::recursive_directory_iterator it{root, fs::directory_options::skip_permission_denied, ec};
    const fs::recursive_directory_iterator done;
    while (!ec && it != done) {
        std::error_code entry_ec;
        if (it->is_regular_file(entry_ec) && !entry_ec) {
            const std::uintmax_t size = it->file_size(entry_ec);
            if (!entry_ec) {
                total += size;
            }
        }
        it.increment(ec);
    }
    return total;
}

int main() {
    std::error_code ec;
    const fs::path root = fs::temp_directory_path(ec);
    if (ec) {
        std::cerr << "no temp directory: " << ec.message() << '\n';
        return 1;
    }
    const std::uintmax_t bytes = tree_size(root, ec);
    std::cout << root.string() << ": " << bytes << " bytes"
              << (ec ? " (walk stopped early)" : "") << '\n';
}
```

A PMR container backed by a stack buffer that fails loudly instead of falling back to the heap:

```cpp
#include <array>
#include <cstddef>
#include <iostream>
#include <memory_resource>
#include <string>
#include <vector>

int main() {
    // Declaration order matters: buffer and arena must outlive every container using them.
    std::array<std::byte, 2048> buffer;
    std::pmr::monotonic_buffer_resource arena{buffer.data(), buffer.size(),
                                              std::pmr::null_memory_resource()};

    std::pmr::vector<std::pmr::string> names{&arena};
    names.reserve(4);
    names.emplace_back("a string long enough to need an allocation of its own");
    names.emplace_back("short");

    for (const auto& name : names) {
        std::cout << name << '\n';
    }
}  // nothing is freed element by element; the arena releases everything at once
```

## Sources

All retrieved on 2026-11-25.

- https://en.cppreference.com/w/cpp/17
- https://en.cppreference.com/w/cpp/compiler_support/17
- https://en.cppreference.com/w/cpp/feature_test
- https://en.cppreference.com/w/cpp/preprocessor/replace (`__cplusplus` values)
- cppreference feature pages under https://en.cppreference.com/w/cpp/ : `language/structured_binding`, `language/if`, `language/class_template_argument_deduction`, `language/copy_elision`, `language/eval_order`, `language/inline`, `language/attributes/nodiscard`, `language/character_literal`, `language/noexcept_spec`, `language/new`, `language/operator_alternative`, `language/storage_duration`, `language/operator_incdec`, `string/basic_string_view`, `string/basic_string_view/data`, `utility/optional`, `utility/variant`, `utility/variant/valueless_by_exception`, `utility/from_chars`, `filesystem`, `algorithm/execution_policy_tag_t`, `memory/polymorphic_allocator`, `memory/monotonic_buffer_resource`, `container/map/try_emplace`, `container/map/extract`, `container/vector/emplace_back`, `thread/scoped_lock`, `types/byte`
- cppreference pages used for deprecation and removal status: `memory/auto_ptr`, `algorithm/random_shuffle`, `utility/functional/unary_function`, `utility/functional/bind12`, `utility/functional/ptr_fun`, `utility/functional/mem_fun`, `utility/functional/not1`, `error/unexpected`, `error/uncaught_exception`, `io/ios_base`, `iterator/iterator`, `header/codecvt`, `locale/wstring_convert`, `types/result_of`, `types/is_literal_type`, `memory/shared_ptr/unique`, `memory/raw_storage_iterator`, `memory/get_temporary_buffer`, `memory/allocator`, `header/ccomplex`, `header/ctgmath`
- https://gcc.gnu.org/projects/cxx-status.html
- https://clang.llvm.org/cxx_status.html
- https://learn.microsoft.com/en-us/cpp/overview/visual-cpp-language-conformance?view=msvc-170
- https://learn.microsoft.com/en-us/cpp/build/reference/std-specify-language-standard-version?view=msvc-170
- https://gcc.gnu.org/onlinedocs/libstdc++/manual/status.html
- https://libcxx.llvm.org/Status/Cxx17.html
- https://cmake.org/cmake/help/latest/prop_tgt/CXX_STANDARD.html
- https://isocpp.github.io/CppCoreGuidelines/CppCoreGuidelines (CP.21, CP.44, SL.str.2)
- https://godbolt.org/api/compilers/c++ and https://godbolt.org/api/compiler/<id>/compile (ids `g162`, `clang2210`, `vcpp_v19_44_VS17_14_x64`, `vcpp_v19_51_VS18_6_x64`)
