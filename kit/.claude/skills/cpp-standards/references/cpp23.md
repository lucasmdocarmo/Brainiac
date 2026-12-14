# C++23

C++23 is published as ISO/IEC 14882:2024. The technical work ended in February 2023 (so `__cplusplus` is `202302L`); the ":2024" suffix is the ISO publication year. It is the current published standard and is mostly a completion release: it fills gaps left by C++20 (ranges, `constexpr`, modules, formatting) and adds a few vocabulary types. Select it with `-std=c++23` on GCC 11+ and Clang 17+; the older spelling `-std=c++2b` works on GCC 11+ (GCC now documents it as deprecated) and Clang 12+. On MSVC, `/std:c++23preview` exists since Visual Studio 2022 17.13, and the stable `/std:c++23` arrived with MSVC Build Tools 14.52 (Visual Studio 2026 18.12, November 2026), where `/std:c++23preview` became a deprecated alias; `/std:c++latest` enables C++23 plus whatever later-draft features MSVC has. Toolsets up to 14.51 ignore `/std:c++23` with warning D9002 (checked on compiler 19.51). In CMake use `set(CMAKE_CXX_STANDARD 23)`; the value `23` is known since CMake 3.20.

Version cells below are the first release that has the feature. MSVC cells use the compiler version (19.4x = Visual Studio 2022 17.x, 19.50/19.51/19.52 = MSVC Build Tools 14.50/14.51/14.52 in Visual Studio 2026). Checked on 2026-11-25.

## Language features

| Feature | What it gives you | Feature-test macro | GCC | Clang | MSVC |
|---|---|---|---|---|---|
| Deducing `this` (explicit object parameter) | The object is a named, deducible parameter: one function for all cv/ref cases, mixins without CRTP, recursive lambdas | `__cpp_explicit_this_parameter` 202110L | 14 | 18 | 19.43 |
| `if consteval` | Branch on "am I being constant-evaluated", and keep a separate run-time path | `__cpp_if_consteval` 202106L | 12 | 14 | 19.44 |
| Multidimensional `operator[]` | `m[i, j]` with any number of arguments | `__cpp_multidimensional_subscript` 202110L | 12 | 15 | 19.42 |
| `static operator()` | Call operator without a hidden `this`; also `static` lambdas | `__cpp_static_call_operator` 202207L | 13 | 16 | 19.44 |
| `static operator[]` | Same for subscripting | `__cpp_multidimensional_subscript` 202211L | 13 | 16 | 19.44 |
| `auto(x)` / `auto{x}` | A prvalue copy of `x` with decayed type | `__cpp_auto_cast` 202110L | 12 | 15 | 19.50 |
| `[[assume(expr)]]` | Tells the optimizer `expr` is true; `expr` is never evaluated | none | 13 | 19 | 19.51 |
| `#elifdef` / `#elifndef` | Shorter conditional chains | none | 12 | 13 | 19.40 |
| `#warning` | Standard diagnostic directive that does not stop translation | none | 13 (older releases accept it as an extension) | yes | 19.50 |
| `uz` / `z` literal suffix | Literals of type `size_t` and its signed counterpart | `__cpp_size_t_suffix` 202011L | 11 | 13 | 19.43 |
| Attributes on lambdas | `[] [[nodiscard]] () { ... }` | none | 9 | 13 | 19.44 |
| Optional `()` in lambdas | `[] mutable { ... }`, `[] -> int { ... }` without an empty parameter list | none | 11 | 13 | 19.44 |
| Lifetime of temporaries in range-`for` | Temporaries in the range initializer live until the loop ends | `__cpp_range_based_for` 202211L | 15 | 20 (cppreference lists 19) | 19.51 |
| Non-literal variables, labels, `goto` in `constexpr` functions | Allowed as long as constant evaluation does not reach them | `__cpp_constexpr` 202110L | 12 | 15 | 19.43 |
| Relaxed `constexpr` rules | Return and parameter types need not be literal; no "must be callable in a constant expression" rule | `__cpp_constexpr` 202207L | 13 | 19 | 19.51 |
| `static constexpr` locals in `constexpr` functions | Lookup tables inside the function that uses them | `__cpp_constexpr` 202211L | 13 | 16 | 19.51 |
| `consteval` propagates up (applied to C++20 as a defect report) | A `constexpr` function that needs an immediate call becomes immediate itself | `__cpp_consteval` 202211L | 14 | 17 | 19.52 |
| Named universal character escapes | `"\N{GREEK SMALL LETTER ALPHA}"` | `__cpp_named_character_escapes` 202207L | 13 | 15 | 19.51 |
| Delimited escape sequences | `"\x{41}"`, `"\o{101}"`, `"\u{1F600}"` | none | 13 | 15 | 19.50 |
| Labels at end of compound statements | `{ ... done: }` is valid, as in C | none | 13 | 16 | 19.51 |
| Alias declarations in init-statements | `for (using T = int; T x : v)` | none | 12 | 14 | 19.50 |
| CTAD from inherited constructors | Deduction guides follow `using Base::Base;` | none | 14 | no | 19.51 |
| Extended floating-point types | Optional `std::float16_t`, `float32_t`, `float64_t`, `float128_t`, `bfloat16_t` in `<stdfloat>` | `__STDCPP_FLOAT16_T__`, `__STDCPP_FLOAT32_T__`, `__STDCPP_FLOAT64_T__`, `__STDCPP_FLOAT128_T__`, `__STDCPP_BFLOAT16_T__` (each defined only if the type exists) | 13 | no | no (the feature is optional) |
| Simpler implicit move | A returned local or parameter is always treated as an rvalue | `__cpp_implicit_move` 202207L | 13 | 13 | 19.50 |
| `import std;` (library feature, needs compiler modules support) | The whole standard library as one named module; `std.compat` adds the global C names | `__cpp_lib_modules` 202207L | 15, with `-fmodules` (GCC documents modules as experimental) | 17 partial; libc++ marks it complete in 19 | 19.36 (partial in 19.35) |

Notes: the 19.51 cells come from cppreference and Microsoft's "C++23 Support in MSVC Build Tools 14.51" post; Microsoft's conformance table (last updated 2026-10-16) still shows "no" for those rows. MSVC 19.51 does not define `__cpp_auto_cast` and reports `__cpp_constexpr` as 202002L even though the features are present, so test MSVC by version, not only by macro. The reverse also happens: a minimal CTAD-through-inherited-constructors case compiles on MSVC 19.30 and later, before the version listed, so a passing test of one case does not show conformance. The macros can also lag on GCC: libstdc++ 15 formats ranges and GCC 14 performs CTAD from inherited constructors, but `__cpp_lib_format_ranges` and the C++23 value of `__cpp_deduction_guides` (202207L) appear only in GCC 16.

## Library features

| Feature | Header | What it gives you | Feature-test macro | libstdc++ | libc++ | MSVC STL |
|---|---|---|---|---|---|---|
| `std::expected<T, E>` | `<expected>` | A value or an error, with `and_then`, `transform`, `or_else`, `transform_error` | `__cpp_lib_expected` 202202L (monadic: 202211L) | 12 (monadic 13) | 16 (monadic 17) | 19.33 (monadic 19.36) |
| `std::print`, `std::println` | `<print>` | Formatted output with compile-time checked format strings | `__cpp_lib_print` 202207L | 14 | 18 | 19.37 |
| `std::mdspan` | `<mdspan>` | Non-owning multidimensional view over contiguous storage | `__cpp_lib_mdspan` 202207L | 16 | 18 | 19.39 |
| `std::generator` | `<generator>` | Coroutine-based lazy input range | `__cpp_lib_generator` 202207L | 14 | no | 19.43 |
| `std::flat_map`, `flat_multimap` | `<flat_map>` | Sorted associative adaptor over sequence containers | `__cpp_lib_flat_map` 202207L | 15 | 20 | 19.51 |
| `std::flat_set`, `flat_multiset` | `<flat_set>` | Same for sets | `__cpp_lib_flat_set` 202207L | 15 | 21 | 19.51 |
| `std::stacktrace` | `<stacktrace>` | Capture and print the call stack | `__cpp_lib_stacktrace` 202011L | 14 (partial in 12); GCC 16.2 links it only with `-lstdc++exp` | no | 19.34 |
| `std::move_only_function` | `<functional>` | Callable wrapper for move-only targets; cv, ref and `noexcept` are part of the signature | `__cpp_lib_move_only_function` 202110L | 12 | no | 19.32 |
| Monadic `optional` (`and_then`, `transform`, `or_else`) | `<optional>` | Chain steps without manual `if (opt)` | `__cpp_lib_optional` 202110L | 12 | 14 | 19.32 |
| `ranges::to` | `<ranges>` | Turn any range into a container | `__cpp_lib_ranges_to_container` 202202L | 14 | 17 | 19.34 |
| Range constructors and `insert_range`/`append_range` (`std::from_range`) | container headers | Build or extend containers from ranges | `__cpp_lib_containers_ranges` 202202L | 15 | 17 | 19.34 |
| `views::zip`, `zip_transform`, `adjacent`, `adjacent_transform` | `<ranges>` | Iterate several ranges, or neighbouring elements, together | `__cpp_lib_ranges_zip` 202110L | 13 | 22 (partial from 15) | 19.37 |
| `views::enumerate` | `<ranges>` | Index plus element | `__cpp_lib_ranges_enumerate` 202302L | 13 | 23 | 19.37 |
| `views::chunk`, `views::slide` | `<ranges>` | Fixed-size blocks and sliding windows | `__cpp_lib_ranges_chunk` / `__cpp_lib_ranges_slide` 202202L | 13 | no | 19.33 |
| `views::chunk_by` | `<ranges>` | Split where a binary predicate fails | `__cpp_lib_ranges_chunk_by` 202202L | 13 | 18 | 19.33 |
| `views::join_with` | `<ranges>` | Flatten with a delimiter | `__cpp_lib_ranges_join_with` 202202L | 13 | 21 | 19.34 |
| `views::cartesian_product` | `<ranges>` | All combinations of several ranges | `__cpp_lib_ranges_cartesian_product` 202207L | 13 | no | 19.37 |
| `views::stride` | `<ranges>` | Every n-th element | `__cpp_lib_ranges_stride` 202207L | 13 | 23 | 19.34 |
| `views::repeat` | `<ranges>` | A value repeated n times or forever | `__cpp_lib_ranges_repeat` 202207L | 13 | 17 | 19.36 |
| `views::as_rvalue` | `<ranges>` | Elements as rvalues, to move out of a range | `__cpp_lib_ranges_as_rvalue` 202207L | 13 | 16 | 19.34 |
| `views::as_const` | `<ranges>` | Read-only view of the elements | `__cpp_lib_ranges_as_const` 202207L | 13 | no | 19.36 |
| `ranges::fold_left` family | `<algorithm>` | Folds with a correct result type; `fold_left_first`, `fold_right`, `*_with_iter` | `__cpp_lib_ranges_fold` 202207L | 13 | 23 (partial from 18) | 19.35 |
| `ranges::contains`, `contains_subrange` | `<algorithm>` | Membership test | `__cpp_lib_ranges_contains` 202207L | 13 | 19 | 19.34 |
| `std::unreachable` | `<utility>` | Marks a point control flow never reaches | `__cpp_lib_unreachable` 202202L | 12 | 15 | 19.32 |
| `std::to_underlying` | `<utility>` | Enum to its underlying integer | `__cpp_lib_to_underlying` 202102L | 11 | 13 | 19.30 |
| `std::byteswap` | `<bit>` | Reverse the bytes of an integer | `__cpp_lib_byteswap` 202110L | 12 | 14 | 19.31 |
| `contains` on strings | `<string>`, `<string_view>` | Substring or character test | `__cpp_lib_string_contains` 202011L | 11 | 12 | 19.30 |
| `string::resize_and_overwrite` | `<string>` | Resize and fill the buffer in one step, without zero-filling first | `__cpp_lib_string_resize_and_overwrite` 202110L | 12 | 14 | 19.31 |
| `std::out_ptr`, `std::inout_ptr` | `<memory>` | Pass smart pointers to C APIs that take `T**` | `__cpp_lib_out_ptr` 202106L | 14 | 19 | 19.30 |
| `std::forward_like` | `<utility>` | Forward a member with the value category of its owner | `__cpp_lib_forward_like` 202207L | 14 | 16 | 19.34 |
| `<spanstream>` | `<spanstream>` | Streams over a caller-provided `std::span` buffer | `__cpp_lib_spanstream` 202106L | 12 | no | 19.31 |
| Modules `std`, `std.compat` | (module) | `import std;` | `__cpp_lib_modules` 202207L | 15 | 19 (partial in 17) | 19.36 |
| `std::is_scoped_enum` | `<type_traits>` | Detect `enum class` | `__cpp_lib_is_scoped_enum` 202011L | 11 | 12 | 19.30 |
| `std::invoke_r` | `<functional>` | `invoke` with a forced result type | `__cpp_lib_invoke_r` 202106L | 12 | 17 | 19.31 |
| `std::bind_back` | `<functional>` | Bind trailing arguments | `__cpp_lib_bind_back` 202202L | 14 | 19 | 19.34 |
| Formatting ranges and tuples | `<format>` | `std::format("{}", vec)`; `?` debug format for strings | `__cpp_lib_format_ranges` 202207L | 15 (the macro only from 16) | 16 | 19.42 |
| `<stdfloat>` | `<stdfloat>` | Names for the optional extended floating-point types | none (see language table) | 13 | no | 19.37 ships the header; it declares no types |
| `<stdatomic.h>` | `<stdatomic.h>` | C atomics usable from C++ | `__cpp_lib_stdatomic_h` 202011L | 12 | 15 | 19.31 |
| `std::start_lifetime_as`, `start_lifetime_as_array` | `<memory>` | Start the lifetime of an implicit-lifetime object in existing bytes | `__cpp_lib_start_lifetime_as` 202207L | 16 | no | 19.51 |

Microsoft states the STL is C++23 feature complete in 14.52; the last piece, `constexpr` `<cmath>`, is opt-in with `/Zc:cmath`. libc++ 23 still lacks `<generator>`, `<stacktrace>`, `<spanstream>`, `move_only_function`, `chunk`, `slide`, `cartesian_product`, `as_const` and `start_lifetime_as` (libc++ status page, confirmed by compiling against libc++ 23.1).

## Deprecated and removed

Removed:

- Garbage-collection support and reachability-based leak detection (`declare_reachable`, `get_pointer_safety` and related functions).
- Concatenation of string literals with different encoding prefixes, such as `u"a" U"b"`.
- Wide character literals that do not fit in one `wchar_t`, and multicharacter wide literals such as `L'ab'`.
- The formatter specialization for `const charT[N]`.

Deprecated:

- `std::aligned_storage` and `std::aligned_union`.
- `std::numeric_limits::has_denorm` and `has_denorm_loss`, with the `float_denorm_style` type.

Reversed deprecations:

- The comma inside `[]` is no longer the deprecated comma operator: `a[i, j]` now passes two arguments to `operator[]`. Code that relied on the old meaning changes behaviour.
- Compound assignment (`+=`, `|=`, ...) to a `volatile` object whose result is not used is no longer deprecated (P2327R1; see `cpp20.md`), and neither are the C `<*.h>` headers.

Behaviour changes that can break C++20 code:

- A returned local variable or parameter is an xvalue (simpler implicit move), so `int& g(int&& x) { return x; }` no longer compiles and `decltype(auto)` with `return (x);` deduces a different type.
- Temporaries in a range-`for` initializer now live for the whole loop; destructor timing changes.
- Identifiers must follow Unicode UAX #31 and be in Normalization Form C.
- User specializations of `std::allocator_traits` are forbidden.
- Format strings are checked during translation; a format string that is not a constant expression needs `std::vformat` with `std::make_format_args`.

## Use it well

- Pick the error channel by who handles the failure. Use `std::expected<T, E>` when the direct caller is expected to handle it and needs to know why; `std::optional<T>` when absence needs no explanation; exceptions when the failure is rare and handled far up the stack.
- Do not call `expected::value()` without checking. It throws `std::bad_expected_access<E>` when there is no value. `operator*` and `operator->` have `has_value()` as a precondition instead (undefined behaviour in C++23 when it does not hold). Prefer `has_value()`, `value_or()` or the monadic members.
- Keep `E` cheap to copy. `value()` on an lvalue copies the error into the `bad_expected_access` it throws.
- Prefer `std::print`/`std::println` to `iostream` formatting for new code. The format string is checked against the argument types during translation. They write to the C stream `stdout` by default; there are overloads for `FILE*` and for `std::ostream&`.
- Use deducing `this` to write one accessor instead of const and non-const twins, and to replace CRTP when the base only needs the derived type inside a member function. An explicit object member function cannot be `static` or `virtual` and takes no trailing cv or ref qualifier.
- Write recursive lambdas as `[](this auto self, ...)`. The older trick of passing the lambda to itself or wrapping it in `std::function` is no longer needed. For a lambda with captures, the explicit object parameter must be the closure type or a class derived from it.
- Treat `std::generator` as single-pass and move-only: its iterator models only `input_iterator` and the copy constructor is deleted. Do not iterate it twice and do not store its iterators.
- Take generator coroutine parameters by value. A reference parameter is stored in the coroutine frame as a reference, so a temporary argument is destroyed before the first element is produced.
- Fill a `flat_map` in bulk, then query it. Inserting or erasing one element has linear cost, and the type does not meet the associative-container rules on iterator invalidation, so do not keep iterators or references across an insertion or erasure. With `std::sorted_unique`, input that is not sorted and unique is undefined behaviour.
- `[[assume(expr)]]` is a promise, not a check. The expression is not evaluated; if it would have been false, the behaviour is undefined. Use it only for facts already guaranteed by earlier code, and keep `assert` or a contract for things that need checking.
- `std::unreachable()` is undefined behaviour when reached. Use it after an exhaustive `switch` over an enum only if out-of-range values really cannot arrive; otherwise terminate or return an error.
- Finish a range pipeline with `std::ranges::to<Container>()` instead of a hand-written loop, and name the element type when the deduced one is not what you want, for example `ranges::to<std::vector<std::string>>()`.
- `std::mdspan` owns nothing. Keep the buffer alive for as long as the view is used, and pass the `mdspan` itself by value.
- Use `std::move_only_function` for callbacks that are stored and invoked but never copied (tasks, completion handlers). It accepts move-only callables, which `std::function` cannot hold.
- `import std;` needs the compiler, the standard library and the build system to agree. CMake supports it from 4.5, only with Ninja generators, and only for Clang 18.1.2+, MSVC toolset 14.36+ and GCC 15+ (16+ on macOS). GCC 16 still requires `-fmodules`.
- Check the standard library, not just the compiler. Clang with libc++ lacks several C++23 library features that libstdc++ and the MSVC STL have. Test `__cpp_lib_*` macros from `<version>` before using a feature in portable code.
- Use `if consteval` to give a function a separate path for constant evaluation. Its braces are mandatory, and the first branch runs only in a manifestly constant-evaluated context.

## Examples

All examples were compiled through Compiler Explorer on 2026-11-25 with `-std=c++23 -Wall -Wextra -Wpedantic -Werror` on GCC 16.2 and Clang 23.1 (once with Compiler Explorer's default libstdc++, once with `-stdlib=libc++`), and additionally on MSVC 19.51 with `/std:c++23preview /W4 /WX /EHsc`. "Accepted" means exit code 0 and empty diagnostics. On 2026-11-30 all six were compiled again at `-O2` (MSVC with `/std:c++latest /permissive-`) and run, on GCC and Clang also under AddressSanitizer and UndefinedBehaviorSanitizer: the results are the ones stated next to each block.

`std::expected` with monadic chaining. Accepted by GCC 16.2, Clang 23.1 (libstdc++ and libc++), MSVC 19.51.

```cpp
#include <charconv>
#include <expected>
#include <format>
#include <print>
#include <string>
#include <string_view>
#include <system_error>

enum class parse_error { empty, not_a_number, out_of_range };

std::expected<int, parse_error> parse_port(std::string_view text) {
    if (text.empty()) {
        return std::unexpected(parse_error::empty);
    }
    int value = 0;
    const char* const last = text.data() + text.size();
    const auto [ptr, ec] = std::from_chars(text.data(), last, value);
    if (ec != std::errc{} || ptr != last) {
        return std::unexpected(parse_error::not_a_number);
    }
    if (value < 1 || value > 65535) {
        return std::unexpected(parse_error::out_of_range);
    }
    return value;
}

std::string describe(std::string_view text) {
    return parse_port(text)
        .transform([](int port) { return std::format("port {}", port); })
        .or_else([](parse_error e) -> std::expected<std::string, parse_error> {
            return std::format("rejected (code {})", static_cast<int>(e));
        })
        .value();
}

int main() {
    std::println("{}", describe("8080"));
    std::println("{}", describe("http"));
    std::println("{}", describe("70000"));
}
```

Deducing `this`: one accessor, a mixin without CRTP, a recursive lambda. Accepted by GCC 16.2, Clang 23.1 (libstdc++ and libc++), MSVC 19.51.

```cpp
#include <print>
#include <string>
#include <utility>

class Document {
public:
    explicit Document(std::string title) : title_(std::move(title)) {}

    // One template replaces the const&, & and && overloads.
    template <class Self>
    auto&& title(this Self&& self) {
        return std::forward<Self>(self).title_;
    }

private:
    std::string title_;
};

// A base-class helper that sees the derived type; the base is not a template.
struct Describable {
    template <class Self>
    std::string describe(this const Self& self) {
        return std::string(self.name()) + " #" + std::to_string(self.id());
    }
};

struct Sensor : Describable {
    const char* name() const { return "sensor"; }
    int id() const { return 7; }
};

int main() {
    Document doc{"draft"};
    doc.title() += " v2";
    const std::string taken = std::move(doc).title();
    std::println("{}", taken);

    std::println("{}", Sensor{}.describe());

    // The lambda refers to itself through its explicit object parameter.
    auto factorial = [](this auto self, unsigned n) -> unsigned long long {
        return n < 2 ? 1ULL : n * self(n - 1);
    };
    std::println("{}", factorial(10u));
}
```

Ranges: `zip`, `enumerate`, `fold_left`, `contains`, `chunk_by`, `ranges::to`, range formatting. Accepted by GCC 16.2, Clang 23.1 (libstdc++ and libc++), MSVC 19.51.

```cpp
#include <algorithm>
#include <functional>
#include <print>
#include <ranges>
#include <string>
#include <vector>

int main() {
    const std::vector<std::string> names{"ada", "bjarne", "grace"};
    const std::vector<int> scores{90, 72, 85};

    for (auto [index, entry] : std::views::zip(names, scores) | std::views::enumerate) {
        const auto& [name, score] = entry;
        std::println("{}: {} = {}", index, name, score);
    }

    const int total = std::ranges::fold_left(scores, 0, std::plus{});
    std::println("total {}", total);
    std::println("has 72: {}", std::ranges::contains(scores, 72));

    const std::vector<int> readings{1, 2, 3, 10, 11, 20};
    const auto runs = readings
        | std::views::chunk_by([](int a, int b) { return b == a + 1; })
        | std::views::transform([](auto run) { return std::ranges::to<std::vector<int>>(run); })
        | std::ranges::to<std::vector>();
    std::println("{}", runs);   // [[1, 2, 3], [10, 11], [20]]
}
```

`std::generator`. Accepted by GCC 16.2, Clang 23.1 with libstdc++, MSVC 19.51. Rejected by Clang 23.1 with libc++ (no `<generator>` header).

```cpp
#include <cstdint>
#include <generator>
#include <print>
#include <ranges>

// The parameter is taken by value, so it lives in the coroutine frame.
std::generator<std::uint64_t> fibonacci(unsigned count) {
    std::uint64_t a = 0;
    std::uint64_t b = 1;
    for (unsigned i = 0; i < count; ++i) {
        co_yield a;
        const std::uint64_t next = a + b;
        a = b;
        b = next;
    }
}

int main() {
    for (const std::uint64_t value : fibonacci(12) | std::views::drop(2)) {
        std::print("{} ", value);
    }
    std::println("");
}
```

`std::mdspan` with multidimensional `operator[]`. Accepted by GCC 16.2, Clang 23.1 with libc++, MSVC 19.51. Rejected by Clang 23.1 with Compiler Explorer's default libstdc++, which predates libstdc++ 16 and has no `<mdspan>`.

```cpp
#include <cstddef>
#include <mdspan>
#include <print>
#include <vector>

double trace(std::mdspan<const double, std::dextents<std::size_t, 2>> m) {
    double sum = 0.0;
    for (std::size_t i = 0; i < m.extent(0) && i < m.extent(1); ++i) {
        sum += m[i, i];
    }
    return sum;
}

int main() {
    std::vector<double> storage(3 * 3, 0.0);   // the vector owns the memory
    std::mdspan grid(storage.data(), 3, 3);    // the mdspan only describes it

    for (std::size_t r = 0; r < grid.extent(0); ++r) {
        for (std::size_t c = 0; c < grid.extent(1); ++c) {
            grid[r, c] = static_cast<double>(r * 10 + c);
        }
    }
    std::println("trace = {}", trace(grid));
}
```

Small additions: `if consteval`, `[[assume]]`, `std::unreachable`, `uz`, `static operator()`, `to_underlying`, `move_only_function`. Accepted by GCC 16.2, Clang 23.1 with libstdc++, MSVC 19.51. Rejected by Clang 23.1 with libc++ (no `std::move_only_function`).

```cpp
#include <cstddef>
#include <functional>
#include <memory>
#include <print>
#include <utility>

enum class Level : unsigned char { low = 1, mid = 2, high = 3 };

constexpr const char* label(Level level) {
    switch (level) {
        case Level::low:  return "low";
        case Level::mid:  return "mid";
        case Level::high: return "high";
    }
    std::unreachable();   // undefined behaviour if any other value arrives
}

constexpr int half(int n) {
    if consteval {
        return n / 2;           // constant evaluation: nothing to assume
    } else {
        [[assume(n >= 0)]];     // a promise to the optimizer, never a check
        return n / 2;
    }
}

struct Doubler {
    static int operator()(int x) { return x * 2; }
};

int main() {
    static_assert(half(10) == 5);

    for (auto i = 0uz; i < 3uz; ++i) {
        const auto level = static_cast<Level>(i + 1);
        std::println("{} {}", std::to_underlying(level), label(level));
    }

    auto owned = std::make_unique<int>(21);
    std::move_only_function<int()> task = [p = std::move(owned)] { return Doubler{}(*p); };
    std::println("{}", task());
    std::println("{}", half(9));
}
```

## Sources

All retrieved 2026-11-25.

- https://isocpp.org/std/the-standard (document number, `__cplusplus` value)
- https://en.cppreference.com/w/cpp/23 and https://en.cppreference.com/w/cpp/compiler_support/23 (feature list, removed and deprecated items, version tables)
- https://en.cppreference.com/w/cpp/feature_test (macro names and values)
- https://gcc.gnu.org/projects/cxx-status.html, https://gcc.gnu.org/gcc-11/changes.html, https://gcc.gnu.org/gcc-15/changes.html, https://gcc.gnu.org/gcc-16/changes.html, https://gcc.gnu.org/onlinedocs/gcc/C-Dialect-Options.html
- https://gcc.gnu.org/onlinedocs/libstdc++/manual/status.html (libstdc++ C++23 table)
- https://clang.llvm.org/cxx_status.html, https://releases.llvm.org/17.0.1/tools/clang/docs/ReleaseNotes.html
- https://libcxx.llvm.org/Status/Cxx23.html
- https://learn.microsoft.com/en-us/cpp/overview/visual-cpp-language-conformance?view=msvc-180
- https://learn.microsoft.com/en-us/cpp/build/reference/std-specify-language-standard-version?view=msvc-180 (this page did not yet list `/std:c++23`)
- https://learn.microsoft.com/en-us/cpp/overview/what-s-new-for-msvc?view=msvc-180 and https://learn.microsoft.com/en-us/visualstudio/releases/2026/release-notes (`/std:c++23` in Build Tools 14.52)
- https://devblogs.microsoft.com/cppblog/c23-support-in-msvc-build-tools-14-51, https://devblogs.microsoft.com/cppblog/c-language-updates-in-msvc-build-tools-v14-50/, https://devblogs.microsoft.com/cppblog/msvc-build-tools-version-14-52-now-generally-available/
- https://github.com/microsoft/STL/wiki/Changelog
- https://cmake.org/cmake/help/latest/prop_tgt/CXX_STANDARD.html, https://cmake.org/cmake/help/latest/manual/cmake-cxxmodules.7.html
- https://eel.is/c++draft/ (generated 2026-08-23): `diff.cpp20`, `expected.object.obs`, `dcl.attr.assume`, `utility.unreachable`, `flat.map.overview`, `coro.generator.class`, `dcl.fct.def.coroutine`, `dcl.fct`, `expr.prim.lambda.closure`, `class.temporary`, `print.fun`, `format.fmt.string`, and the header synopses
- https://godbolt.org/api/compilers/c++ and https://godbolt.org/api/compiler/<id>/compile (flag acceptance per compiler version, example builds)
