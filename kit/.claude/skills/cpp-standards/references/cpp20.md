# C++20

C++20 is ISO/IEC 14882:2020, published in December 2020. Its four headline additions are concepts, modules, coroutines and ranges, alongside the three-way comparison operator, wider `constexpr`, `std::format`, and new concurrency and calendar facilities. Select it with `-std=c++20` on GCC and Clang (`-std=c++2a` in GCC 9 and Clang 9 and earlier; `-std=gnu++20` adds GNU extensions), with `/std:c++20` on MSVC (added in Visual Studio 2019 version 16.11; it also turns on `/permissive-`), and in CMake with `set(CMAKE_CXX_STANDARD 20)` (the value `20` is accepted from CMake 3.12). GCC 16 compiles as C++20 by default and states that the C++20 ABI was not stable before GCC 16; Clang still defaults to C++17 and MSVC to `/std:c++14`. `__cplusplus` is `202002L` (MSVC needs `/Zc:__cplusplus` to report it).

## Language features

Compiler columns show the first release with the feature; "partial" is repeated where a source says so. GCC and Clang values come from the cppreference C++20 support table checked against each vendor's status page (the vendor page wins where they differ, and the difference is noted). The MSVC column is the Visual Studio release from Microsoft's conformance table. "—" means the cppreference feature-test table lists no macro.

| Feature | What it gives you | Feature-test macro | GCC | Clang | MSVC |
|---|---|---|---|---|---|
| Concepts and `requires` | Named, checkable requirements on template arguments; overloads ordered by constraints | `__cpp_concepts` (201907L; 202002L with conditionally trivial special members) | 10 | 10 (P0848R3: 19, P0857R0: 16) | VS 2019 16.3 (cppreference: partial until VS 2022 17.0) |
| Abbreviated function templates | `void f(std::integral auto x)`; each `auto` is its own template parameter | `__cpp_concepts` | 10 | 10 | VS 2019 16.9 |
| Modules | `export module m;` / `import m;` instead of textual inclusion | `__cpp_modules` (201907L) | 11 (partial; needs `-fmodules`, documented as experimental) | 15 per Clang page (cppreference: 8, partial); related papers land up to Clang 23 | VS 2019 16.8 |
| Coroutines (`co_await`, `co_yield`, `co_return`) | Functions that can suspend and resume | `__cpp_impl_coroutine` (201902L) | 10 with `-fcoroutines`; 11 with `-std=c++20` alone | partial per Clang page: complete except on Windows targets | VS 2019 16.8 |
| Three-way comparison `<=>`, defaulted comparisons | One operator yields all orderings; `= default` generates member-wise comparison | `__cpp_impl_three_way_comparison` (201907L) | 10 | 10 | VS 2019 16.0 (follow-up papers through 16.7) |
| Designated initializers | `T{.x = 1, .y = 2}` for aggregates | `__cpp_designated_initializers` (201707L) | 8 | 10 | VS 2019 16.1 |
| `consteval` (immediate functions) | Functions whose every call must be a compile-time constant | `__cpp_consteval` (201811L) | 10 (partial), 11 | 17 | VS 2019 16.8 (partial), 16.10 |
| `constinit` | Requires static initialization of a variable without making it `const` | `__cpp_constinit` (201907L) | 10 | 10 | VS 2019 16.10 |
| `constexpr` virtual functions | Virtual calls in constant expressions | `__cpp_constexpr` (201907L) | 9 | 9 | VS 2019 16.9 |
| `constexpr` `try`/`catch` | A `try` block may appear in a `constexpr` function | `__cpp_constexpr` (201907L) | 9 | 8 | VS 2019 16.5 |
| `constexpr` dynamic allocation | `new`/`delete` during constant evaluation, freed before it ends | `__cpp_constexpr_dynamic_alloc` (201907L) | 10 | 10 | VS 2019 16.9 |
| `constexpr` `std::vector` and `std::string` (library) | Containers usable inside constant evaluation | `__cpp_lib_constexpr_vector`, `__cpp_lib_constexpr_string` (201907L) | libstdc++ 12 | libc++ 15 | VS 2019 16.10 |
| `std::is_constant_evaluated` | Detect constant evaluation inside a `constexpr` function | `__cpp_lib_is_constant_evaluated` (201811L) | 9 | 9 | VS 2019 16.5 |
| `char8_t` | Distinct type for UTF-8 code units; `u8""` literals use it | `__cpp_char8_t` (201811L) | 9 | 7 (on by default with `-std=c++20` from Clang 8) | VS 2019 16.2 |
| `[[likely]]`, `[[unlikely]]` | Branch probability hints | `__has_cpp_attribute(likely)` (201803L) | 9 | 12 | VS 2019 16.6 |
| `[[no_unique_address]]` | Lets an empty member share its address with another member | `__has_cpp_attribute(no_unique_address)` (201803L) | 9 | 9 | VS 2019 16.9 parses it; MSVC ignores it and offers `[[msvc::no_unique_address]]` |
| `[[nodiscard("reason")]]` | Message shown with the discarded-value warning | `__has_cpp_attribute(nodiscard)` (201907L) | 10 | 9 | VS 2019 16.5 |
| Range-`for` with initializer | `for (auto v = make(); auto& x : v)` | — | 9 | 8 | VS 2019 16.5 |
| Lambda: explicit template parameters | `[]<class T>(T a, T b) { }` | `__cpp_generic_lambdas` (201707L) | 8 | 9 | VS 2019 16.2 |
| Lambda: pack expansion in init-capture | `[...args = std::move(args)]` | `__cpp_init_captures` (201803L) | 9 | 9 | VS 2019 16.2 |
| Lambda: default-constructible and assignable when captureless | Closure types usable as, for example, comparator type arguments | — | 9 | 8 | VS 2019 16.2 |
| Lambda: allowed in unevaluated contexts | `decltype([] { })`, lambdas in template arguments | — | 9 | 17 | VS 2019 16.8 |
| Lambda: `[=, this]` allowed, implicit `this` capture by `[=]` deprecated | Makes the capture of the object pointer explicit | — | 8 / 9 | 6 / 7 | VS 2019 16.2 |
| Class types as non-type template parameters | Structural class types and floating-point values as template arguments | `__cpp_nontype_template_args` (201911L) | 9 (P1907R1: 10 partial, 11) | 12 (P1907R1: 18, partial) | VS 2019 16.6 (cppreference: complete in 16.9) |
| `using enum` | Bring enumerators into scope | `__cpp_using_enum` (201907L) | 11 | 13 | VS 2019 16.4 |
| Aggregate initialization with parentheses | `T(1, 2)` initializes an aggregate | `__cpp_aggregate_paren_init` (201902L) | 10 | 16 | VS 2019 16.8 |
| `explicit(bool)` | Conditionally explicit constructors and conversions | `__cpp_conditional_explicit` (201806L) | 9 | 9 | VS 2019 16.4 |
| CTAD for aggregates and alias templates | Deduction without writing guides for aggregates; deduction through aliases | `__cpp_deduction_guides` (201907L) | 10 (P2082R1: 11) | 17 (aggregates), 19 partial (aliases) | VS 2019 16.7 |
| `typename` optional in more contexts | Fewer `typename` disambiguators | — | 9 | 16 | VS 2019 16.9 |
| `__VA_OPT__` | Conditional tokens in variadic macros | — | 8 (partial), 12 | 9 | VS 2019 16.5 |
| Language feature-test macros | `__cpp_*` and `__has_cpp_attribute` are part of the standard | — | 5 | 3.4 | VS 2017 15.8 (partial), VS 2019 16.0 |
| Aggregates may not have user-declared constructors | Even `= default` or `= delete` constructors now prevent aggregate status | — | 9 | 8 | VS 2019 16.0 |
| Some uses of `volatile` deprecated | See "Deprecated and removed" | — | 10 | 10 | VS 2019 16.7 |
| Comma in subscript deprecated | `a[b, c]` warns | — | 10 | 9 | VS 2019 16.5 |
| Signed integers are two's complement | The representation is fixed; overflow is still undefined | — | 9 | 9 | cppreference: "Yes"; Microsoft table: VS 2022 17.14 |

## Library features

| Feature | Header | What it gives you | Feature-test macro |
|---|---|---|---|
| Ranges, constrained algorithms, views | `<ranges>`, `<algorithm>`, `<iterator>` | `std::ranges::` algorithms taking ranges and projections; lazy composable `std::views` | `__cpp_lib_ranges` (201911L) |
| `std::span` | `<span>` | Non-owning view of a contiguous sequence, fixed or dynamic extent | `__cpp_lib_span` (202002L) |
| Text formatting | `<format>` | `std::format`, `std::vformat`, `std::formatter` | `__cpp_lib_format` (201907L) |
| Concepts library | `<concepts>` | `std::integral`, `std::same_as`, `std::invocable`, ... | `__cpp_lib_concepts` (202002L) |
| Comparison support | `<compare>` | `std::strong_ordering`, `std::partial_ordering`, `std::weak_ordering`, comparison concepts | `__cpp_lib_three_way_comparison` (201907L) |
| Coroutine support | `<coroutine>` | `std::coroutine_handle`, `std::suspend_always`, `std::suspend_never` | `__cpp_lib_coroutine` (201902L) |
| `std::jthread`, `std::stop_token`, `std::stop_source` | `<thread>`, `<stop_token>` | Thread that joins on destruction, with cooperative cancellation | `__cpp_lib_jthread` (201911L) |
| `std::counting_semaphore`, `std::binary_semaphore` | `<semaphore>` | Lightweight signalling primitive | `__cpp_lib_semaphore` (201907L) |
| `std::latch` | `<latch>` | Single-use countdown gate | `__cpp_lib_latch` (201907L) |
| `std::barrier` | `<barrier>` | Reusable rendezvous point for a group of threads | `__cpp_lib_barrier` (201907L) |
| `atomic::wait`, `notify_one`, `notify_all` | `<atomic>` | Block until an atomic value changes | `__cpp_lib_atomic_wait` (201907L) |
| `std::atomic<std::shared_ptr<T>>` | `<memory>` | Atomic shared and weak pointers as class specializations | `__cpp_lib_atomic_shared_ptr` (201711L) |
| `std::atomic_ref` | `<atomic>` | Atomic operations on an existing non-atomic object | `__cpp_lib_atomic_ref` (201806L) |
| `std::bit_cast` | `<bit>` | Reinterpret the bytes of one trivially copyable type as another of the same size | `__cpp_lib_bit_cast` (201806L) |
| `std::popcount`, `countl_zero`, `countr_zero`, `rotl`, `rotr`, ... | `<bit>` | Bit counting and rotation on unsigned integers | `__cpp_lib_bitops` (201907L) |
| `std::has_single_bit`, `bit_ceil`, `bit_floor`, `bit_width` | `<bit>` | Power-of-two queries | `__cpp_lib_int_pow2` (202002L) |
| `std::endian` | `<bit>` | Byte order of the target as an enumeration | `__cpp_lib_endian` (201907L) |
| Mathematical constants | `<numbers>` | `std::numbers::pi`, `e`, `sqrt2`, ... as variable templates | `__cpp_lib_math_constants` (201907L) |
| `std::source_location` | `<source_location>` | File, line and function of the call site without macros | `__cpp_lib_source_location` (201907L) |
| `std::osyncstream` | `<syncstream>` | Writes to a shared stream that are not interleaved and are free of data races | `__cpp_lib_syncbuf` (201803L) |
| Calendars and time zones | `<chrono>` | `year_month_day`, `zoned_time`, time-zone database, new clocks | `__cpp_lib_chrono` (201907L) |
| `std::erase`, `std::erase_if` | each container header | One call replaces the erase-remove idiom | `__cpp_lib_erase_if` (202002L) |
| `contains` for associative containers | `<map>`, `<set>`, `<unordered_map>`, `<unordered_set>` | Membership test returning `bool` | — |
| `starts_with`, `ends_with` | `<string>`, `<string_view>` | Prefix and suffix tests | `__cpp_lib_starts_ends_with` (201711L) |
| `std::to_array` | `<array>` | Build a `std::array` from a built-in array or braced list | `__cpp_lib_to_array` (201907L) |
| `std::midpoint`, `std::lerp` | `<numeric>`, `<cmath>` | Overflow-aware midpoint; linear interpolation | `__cpp_lib_interpolate` (201902L) |
| `std::ssize` | `<iterator>` | Signed size of a container or array | `__cpp_lib_ssize` (201902L) |
| `std::make_shared` for arrays | `<memory>` | `std::make_shared<T[]>(n)` | `__cpp_lib_shared_ptr_arrays` (201707L) |
| `std::bind_front` | `<functional>` | Bind leading arguments of a callable | `__cpp_lib_bind_front` (201907L) |
| `std::remove_cvref` | `<type_traits>` | Strip reference and cv-qualifiers in one step | `__cpp_lib_remove_cvref` (201711L) |
| `std::type_identity` | `<type_traits>` | Identity trait, used to block template argument deduction | `__cpp_lib_type_identity` (201806L) |
| `std::assume_aligned` | `<memory>` | Tell the compiler a pointer is aligned | `__cpp_lib_assume_aligned` (201811L) |
| `std::to_address` | `<memory>` | Raw pointer from a fancy or raw pointer without dereferencing | `__cpp_lib_to_address` (201711L) |
| `std::is_bounded_array`, `is_unbounded_array` | `<type_traits>` | Distinguish `T[N]` from `T[]` | `__cpp_lib_bounded_array_traits` (201902L) |
| `std::cmp_equal`, `cmp_less`, ..., `std::in_range` | `<utility>` | Integer comparisons that are correct across signedness | `__cpp_lib_integer_comparison_functions` (202002L) |
| `<version>` | `<version>` | Defines the library feature-test macros without pulling in other headers | — |

Library availability that differs by implementation (cppreference and vendor status pages):

- `<ranges>`: libstdc++ GCC 10; libc++ 15 (cppreference: experimental flag needed before 16); MSVC VS 2019 16.10.
- `<format>`: libstdc++ GCC 13; libc++ 17 per cppreference (the libc++ page says complete since 14 with the macro set from 19); MSVC VS 2019 16.10.
- `std::jthread`/`stop_token`: GCC 10; libc++ 20 (from 18 behind `-fexperimental-library`); VS 2019 16.9. Semaphores, latch, barrier, atomic waiting: GCC 11, libc++ 11, VS 2019 16.9.
- Calendars and time zones: complete in GCC 14 (partial from 11); partial in libc++; VS 2019 16.10. `<syncstream>`: GCC 11, libc++ 18 (listed as experimental), VS 2019 16.10.
- `std::atomic<std::shared_ptr>`: GCC 12, VS 2019 16.7, not implemented in libc++. `std::source_location`: GCC 11, libc++ 16, VS 2019 16.10.
- MSVC: Microsoft's table still marks `<format>`, chrono formatting and the range views as available only under `/std:c++latest` in VS 2019 16.10 and 16.11. They are available under `/std:c++20` from VS 2022 17.2 and VS 2019 16.11.14 (Microsoft STL issue 1814; checked on Compiler Explorer: VS 2022 17.0 and 17.1 reject them in `/std:c++20` with a message pointing to that issue, 17.2 accepts them). The examples below use `/std:c++20` on VS 2022 17.14.

## Deprecated and removed

Removed in C++20 (deprecated in C++17 unless noted): `std::result_of`, `std::is_literal_type`, `std::shared_ptr::unique`, `std::uncaught_exception`, `std::raw_storage_iterator`, `std::get_temporary_buffer`, `std::not1`/`std::not2`, `std::allocator<void>` and the old `std::allocator` members, and the headers `<ccomplex>`, `<ctgmath>`, `<cstdalign>`, `<cstdbool>`, `<ciso646>` (the `.h` forms remain).

Deprecated in C++20:

| Entity | Status after C++20 |
|---|---|
| Implicit capture of `this` by `[=]` | still deprecated; write `[=, this]` or `[=, *this]` |
| Comma expression in a subscript, `a[b, c]` | deprecation ended in C++23, where the syntax was given a new meaning |
| `volatile`: `++`/`--`, assignment whose result is used, `volatile` parameters and return types, `volatile` structured bindings | still deprecated per cppreference |
| `volatile` compound assignment (`+=`, `&=`, ...) | deprecated by P1152R4, then reversed by P2327R1 "De-deprecating volatile compound operations" (GCC 13, Clang 15, VS 2022 17.14); P2327R1 proposed only the bitwise ones (or, and, xor); the text adopted (C++23 [expr.ass], example in [depr.volatile.type]: `brachiosaur += neck; // OK`) allows every compound assignment to a volatile object whose result is not used. GCC 16.2 and Clang 23.1 do not warn on it in C++20, C++23 or C++26 mode |
| `std::is_pod` | still deprecated |
| `std::rel_ops` | still deprecated |
| `std::atomic_load`, `std::atomic_store`, ... overloads for `std::shared_ptr` | removed in C++26; use `std::atomic<std::shared_ptr<T>>` |
| `std::atomic_init` | still deprecated |
| `std::filesystem::u8path` | still deprecated |

Behavior changes that break older code: `u8""` literals have type `const char8_t[N]` and `u8''` has type `char8_t`; a class with any user-declared constructor is no longer an aggregate.

## Use it well

- Treat a view as a cheap reference to someone else's elements. Views are lazy and are required to move in constant time, so they do not own the data they traverse: keep the underlying range alive and do not return a view of a local container.
- Expect `std::ranges::dangling` when an algorithm that returns an iterator is given an rvalue range that is not a borrowed range. The placeholder type turns a would-be dangling iterator into a compile error at the point of use.
- Do not pass a `filter_view` by `const&` and expect to iterate it. Its `begin()` is a non-const member that caches the first match so that repeated calls stay amortized constant time.
- Build refined constraints out of named concepts. Subsumption compares atomic constraints by where they come from, so two overloads that repeat the same raw trait expression are ambiguous, while `Derived = Base<T> && ...` is correctly seen as more constrained.
- Remember that every `auto` parameter of an abbreviated function template is a separate template parameter; use a named parameter when two arguments must have the same type.
- Default `operator<=>` when member-wise ordering is right; a defaulted `operator==` is then declared for you. If you write `operator<=>` by hand, write `operator==` as well: `==` and `!=` never fall back to `<=>`, which lets equality stop early (for example on a size mismatch) instead of ordering the elements.
- Write designated initializers in declaration order, without mixing them with positional initializers, nesting (`.a.b`) or array designators. Those C forms are not valid C++.
- Pass coroutine arguments by value unless the caller is guaranteed to outlive the coroutine. Reference parameters stay references inside the coroutine state and may dangle after the first suspension (Core Guidelines CP.53); for the same reason do not make a capturing lambda a coroutine (CP.51).
- Plan for a coroutine return type. C++20 provides only the low-level pieces in `<coroutine>`; `std::generator` arrives in C++23, and the coroutine state is heap-allocated unless the compiler can elide it.
- Check the toolchain before adopting modules. GCC needs `-fmodules` and documents its support as experimental; CMake supports `FILE_SET ... TYPE CXX_MODULES` from 3.28 with Ninja 1.11 or newer or the Visual Studio 17 2022 and 18 2026 generators, and requires MSVC toolset 14.34, Clang 16 or GCC 14 (clang-cl 19.1 from CMake 4.4, Ninja only); CMake 4.5 still does not support header units.
- Let the compiler check format strings: `std::format` validates a literal pattern against its arguments at compile time (P2216R3, applied to C++20 as a defect report). For a pattern known only at run time use `std::vformat` and handle `std::format_error`.
- Bounds-check `std::span` access yourself. `operator[]` with an out-of-range index is undefined behavior in C++20, and `span::at` only exists from C++26.
- Prefer `std::jthread` to `std::thread`: its destructor requests a stop and joins, whereas destroying a joinable `std::thread` calls `std::terminate`. Take a `std::stop_token` parameter and poll it so the join can complete.
- Use `consteval` when a run-time call would be a bug and `constexpr` when both evaluation times are acceptable. `if constexpr (std::is_constant_evaluated())` is always true; use a plain `if`.
- Use `constinit` for globals that must not depend on dynamic initialization order: the program is ill-formed unless the variable is statically initialized. It does not make the variable `const`, and it cannot be combined with `constexpr`.
- Free every allocation before a constant evaluation ends. A `constexpr` function may use `std::vector` or `std::string` internally, but the storage has to be released within the same evaluation.
- Audit `u8` literals when moving a code base to C++20. Their type changed to `char8_t`, so code that passes them to `char`-based APIs stops compiling.
- Use `[[msvc::no_unique_address]]` alongside `[[no_unique_address]]` when MSVC layout matters; cppreference documents that MSVC ignores the standard spelling.
- Do not read "two's complement" as "wrapping": signed overflow is still undefined behavior. Compare integers of different signedness with `std::cmp_less` and friends instead of a cast.
- Check class types before using them as non-type template parameters: they must be structural (public, non-mutable members and bases of structural type).

## Examples

All examples were compiled on 2026-11-25 through the Compiler Explorer API with GCC 16.2 and Clang 22.1.0 (`-std=c++20 -Wall -Wextra -Wpedantic -Werror`) and with MSVC 19.44 (VS 2022 17.14) and MSVC 19.51 (VS 18.6) (`/std:c++20 /W4 /WX /permissive- /EHsc`): exit code 0 and no diagnostics on all four. The GCC builds were also linked and run. On 2026-11-30 all five were compiled again at `-O2` on GCC 16.2, Clang 23.1 (with libstdc++ and with `-stdlib=libc++`) and MSVC 19.51, and run on all of them and under AddressSanitizer and UndefinedBehaviorSanitizer on GCC and Clang: no diagnostics, exit code 0. There is no modules example because a multi-file module build was not verified through that API.

Concepts, an abbreviated function template per constraint, and overload selection by subsumption:

```cpp
#include <concepts>
#include <iostream>
#include <string>

template <class T>
concept Shape = requires(const T& s) {
    { s.area() } -> std::convertible_to<double>;
};

// Built on top of Shape, so it subsumes Shape during overload resolution.
template <class T>
concept NamedShape = Shape<T> && requires(const T& s) {
    { s.name() } -> std::convertible_to<std::string>;
};

std::string report(const Shape auto& s) {
    return "area " + std::to_string(s.area());
}

std::string report(const NamedShape auto& s) {  // more constrained: preferred when it applies
    return s.name() + ": area " + std::to_string(s.area());
}

struct Square {
    double side;
    double area() const { return side * side; }
};

struct Circle {
    double radius;
    double area() const { return 3.14159265358979 * radius * radius; }
    std::string name() const { return "circle"; }
};

static_assert(Shape<Square> && !NamedShape<Square>);
static_assert(NamedShape<Circle>);
static_assert(!Shape<int>);

int main() {
    std::cout << report(Square{2.0}) << '\n' << report(Circle{1.0}) << '\n';
}
```

Range algorithms with a projection, a lazy view pipeline, and `std::ranges::dangling`:

```cpp
#include <algorithm>
#include <concepts>
#include <iostream>
#include <ranges>
#include <string>
#include <vector>

struct Employee {
    std::string name;
    int age;
    double salary;
};

int main() {
    std::vector<Employee> staff{
        {"Ana", 41, 5200.0}, {"Bruno", 29, 4100.0}, {"Carla", 52, 6100.0}, {"Davi", 45, 3900.0}};

    std::ranges::sort(staff, std::ranges::greater{}, &Employee::salary);  // projection

    // Lazy and non-owning: nothing runs until the loop pulls elements, and `staff` must stay alive.
    auto senior_names = staff
                        | std::views::filter([](const Employee& e) { return e.age >= 40; })
                        | std::views::transform(&Employee::name)
                        | std::views::take(2);
    for (const std::string& name : senior_names) {
        std::cout << name << '\n';
    }

    // A temporary container is not a borrowed range, so the iterator result is replaced.
    [[maybe_unused]] auto lost = std::ranges::max_element(std::vector{3, 1, 2});
    static_assert(std::same_as<decltype(lost), std::ranges::dangling>);

    auto squares = std::views::iota(1, 6) | std::views::transform([](int x) { return x * x; });
    std::cout << std::ranges::distance(squares) << " squares, last " << squares.back() << '\n';
}
```

Defaulted `<=>`, designated initializers, `using enum` and `contains`:

```cpp
#include <compare>
#include <iostream>
#include <set>
#include <string>

struct Version {
    int major_part{};
    int minor_part{};
    int patch{};
    // Member-wise comparison in declaration order; a defaulted operator== comes with it.
    auto operator<=>(const Version&) const = default;
};

enum class Channel { stable, beta };

struct Release {
    std::string name;
    Version version;
    Channel channel = Channel::stable;
};

static_assert(Version{1, 2, 3} < Version{1, 3, 0});
static_assert(Version{1, 2, 3} == Version{1, 2, 3});

int main() {
    using enum Channel;
    // Designators must follow the declaration order of the members.
    const Release release{.name = "core",
                          .version = {.major_part = 2, .minor_part = 1, .patch = 0},
                          .channel = beta};

    const std::set<Version> seen{{1, 0, 0}, {2, 1, 0}};
    std::cout << release.name << (release.channel == beta ? " beta " : " stable ")
              << (seen.contains(release.version) ? "known" : "new") << '\n';
}
```

`std::format` with a compile-time checked pattern, `std::vformat` for a run-time pattern, `std::source_location`:

```cpp
#include <format>
#include <iostream>
#include <source_location>
#include <string>
#include <string_view>

void log(std::string_view message,
         const std::source_location where = std::source_location::current()) {
    std::cout << std::format("{}:{} {}\n", where.function_name(), where.line(), message);
}

// The pattern is only known at run time, so the compiler cannot check it.
std::string render(std::string_view pattern, int value) {
    try {
        return std::vformat(pattern, std::make_format_args(value));
    } catch (const std::format_error& error) {
        return std::string{"bad pattern: "} + error.what();
    }
}

int main() {
    // A literal pattern is validated against the argument types during compilation.
    log(std::format("{:>8.3f}|{:#06x}|{:^7}|", 3.14159, 255, "mid"));
    std::cout << render("{:05d}", 42) << '\n' << render("{:%}", 42) << '\n';
}
```

A minimal generator coroutine with by-value parameters:

```cpp
#include <coroutine>
#include <exception>
#include <iostream>
#include <utility>

// C++20 ships the coroutine machinery but no ready-made return type, so this is a minimal one.
template <class T>
class Generator {
public:
    struct promise_type {
        T current{};

        Generator get_return_object() {
            return Generator{std::coroutine_handle<promise_type>::from_promise(*this)};
        }
        std::suspend_always initial_suspend() noexcept { return {}; }
        std::suspend_always final_suspend() noexcept { return {}; }
        std::suspend_always yield_value(T value) noexcept {
            current = std::move(value);
            return {};
        }
        void return_void() noexcept {}
        void unhandled_exception() { std::terminate(); }
    };

    explicit Generator(std::coroutine_handle<promise_type> handle) noexcept : handle_{handle} {}
    Generator(Generator&& other) noexcept : handle_{std::exchange(other.handle_, {})} {}
    ~Generator() {
        if (handle_) {
            handle_.destroy();
        }
    }

    bool next() {
        handle_.resume();
        return !handle_.done();
    }
    const T& value() const noexcept { return handle_.promise().current; }

private:
    std::coroutine_handle<promise_type> handle_;
};

// `count` is taken by value: it is copied into the coroutine state and stays valid.
Generator<unsigned long long> fibonacci(unsigned count) {
    unsigned long long a = 0;
    unsigned long long b = 1;
    for (unsigned i = 0; i < count; ++i) {
        co_yield a;
        a = std::exchange(b, a + b);
    }
}

int main() {
    auto sequence = fibonacci(10);
    while (sequence.next()) {
        std::cout << sequence.value() << ' ';
    }
    std::cout << '\n';
}
```

## Sources

All retrieved on 2026-11-25.

- https://en.cppreference.com/w/cpp/20
- https://en.cppreference.com/w/cpp/compiler_support/20
- https://en.cppreference.com/w/cpp/feature_test
- https://en.cppreference.com/w/cpp/preprocessor/replace (`__cplusplus` values)
- cppreference feature pages under https://en.cppreference.com/w/cpp/ : `language/constraints`, `language/function_template`, `language/modules`, `language/coroutines`, `language/default_comparisons`, `language/aggregate_initialization`, `language/consteval`, `language/constinit`, `language/constant_expression`, `language/initialization`, `language/lambda`, `language/cv`, `language/operator_assignment`, `language/operator_member_access`, `language/operator_arithmetic`, `language/string_literal`, `language/character_literal`, `language/template_parameters`, `language/attributes/no_unique_address`, `language/attributes/nodiscard`, `types/is_constant_evaluated`, `ranges/view`, `ranges/dangling`, `ranges/filter_view`, `utility/format/format`, `utility/format/vformat`, `container/span/operator_at`, `container/span/at`, `thread/jthread/~jthread`, `thread/thread/~thread`, `coroutine`, `numeric/bit_cast`, `utility/intcmp`
- cppreference pages used for deprecation and removal status: `types/result_of`, `types/is_literal_type`, `types/is_pod`, `memory/shared_ptr/unique`, `memory/shared_ptr/atomic`, `error/uncaught_exception`, `memory/raw_storage_iterator`, `memory/get_temporary_buffer`, `memory/allocator`, `utility/functional/not1`, `utility/rel_ops/operator_cmp`, `atomic/atomic_init`, `filesystem/path/u8path`, `header/ccomplex`, `header/ctgmath`, `header/cstdalign`, `header/cstdbool`, `header/ciso646`
- https://gcc.gnu.org/projects/cxx-status.html and https://gcc.gnu.org/onlinedocs/gcc/C_002b_002b-Modules.html
- https://clang.llvm.org/cxx_status.html
- https://learn.microsoft.com/en-us/cpp/overview/visual-cpp-language-conformance?view=msvc-170
- https://learn.microsoft.com/en-us/cpp/build/reference/std-specify-language-standard-version?view=msvc-170
- https://gcc.gnu.org/onlinedocs/libstdc++/manual/status.html
- https://libcxx.llvm.org/Status/Cxx20.html
- https://www.iso.org/standard/79358.html
- https://www.open-std.org/jtc1/sc22/wg21/docs/papers/2019/p1185r2.html and https://www.open-std.org/jtc1/sc22/wg21/docs/papers/2019/p1152r4.html
- https://cmake.org/cmake/help/latest/prop_tgt/CXX_STANDARD.html, https://cmake.org/cmake/help/latest/manual/cmake-cxxmodules.7.html, https://cmake.org/cmake/help/latest/manual/cmake-buildsystem.7.html
- https://isocpp.github.io/CppCoreGuidelines/CppCoreGuidelines (CP.51, CP.53)
- https://godbolt.org/api/compilers/c++ and https://godbolt.org/api/compiler/<id>/compile (ids `g162`, `clang2210`, `vcpp_v19_44_VS17_14_x64`, `vcpp_v19_51_VS18_6_x64`)
