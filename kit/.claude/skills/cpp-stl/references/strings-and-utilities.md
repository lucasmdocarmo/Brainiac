# Strings and utilities

`std::string` and `std::string_view`, number conversion, formatting, and the vocabulary types
`optional`, `variant`, `any`, `expected`, `tuple`, `pair` and the function wrappers. Checked against
cppreference and the working draft on 2026-11-26. The examples were compiled and run on GCC 16.2,
Clang 23.1 (libstdc++ 15 and libc++ 23) and MSVC 19.51 unless a note under the block says otherwise.

## `std::string` and `std::string_view`

| | `std::string` | `std::string_view` (C++17) |
|---|---|---|
| Owns the characters | yes | no: a pointer and a length |
| Null-terminated | yes since C++11: `c_str()` and `data()` point at a terminated array | **not guaranteed**: `data()` may point into the middle of a larger buffer |
| Copy | copies the characters | copies two words; pass it by value |
| Can modify the characters | yes | no |
| Valid until | the string is destroyed, or modified in a way that invalidates (`.claude/skills/cpp-stl/references/invalidation.md`) | the viewed buffer is destroyed or reallocated |
| Conversion | from `string_view`: `explicit` (it copies) | from `string`: implicit |

Rules:

- **Parameter that is only read:** `std::string_view`. It accepts a `std::string`, a literal and a
  pointer with a length without copying. Exception: if the function must pass a null-terminated
  string on (to a C API), take `const std::string&`, because a view cannot promise the terminator.
- **Parameter that is stored:** take `std::string` by value and move it into place.
- **Return type:** `std::string`, unless the result views data the caller owns.
- **Never initialise a `string_view` from a temporary `string`**: `std::string_view v = a + b;`
  views a string destroyed at the end of that statement.
- **Never store a `string_view` (or use it as a map key) unless something else keeps the characters
  alive** for at least as long.
- Constructing a `string` or a `string_view` from `nullptr` is undefined behaviour before C++23 and
  does not compile from C++23 (`basic_string_view(std::nullptr_t) = delete`).
- A view or string can contain `'\0'` characters; functions that take a `const char*` alone stop at
  the first one.
- `starts_with` and `ends_with` are C++20; `contains` is C++23; before that use
  `s.find(x) != std::string::npos` or `s.compare(0, n, prefix) == 0`.
- **The small-string optimisation is an implementation detail.** Whether a short string avoids
  allocation, and up to what length, is not specified. What the standard does specify is its
  consequence: `swap` and move of a string may invalidate iterators, pointers and references.
  Measured on 2026-11-30 with a counting `operator new`: an empty `std::string` has a capacity of 15
  characters in libstdc++ 16 and the MSVC STL 19.51 and 22 in libc++ 23 (`sizeof` 32, 32 and 24
  bytes), and a string one character longer allocated. On a hot path, a `std::string` built per
  message that can exceed that length is an allocation per message: keep the text in a
  `std::string_view` over the message buffer, or in a reused, reserved string.
- `reserve` and `shrink_to_fit` behave as for `vector`: capacity, not size; a non-binding request.

```cpp
// C++17
#include <cassert>
#include <string>
#include <string_view>
#include <type_traits>

std::string_view first_word(std::string_view text) {   // a view in, a view of the same buffer out
    return text.substr(0, text.find(' '));             // substr on a view copies nothing
}

int main() {
    const std::string owner = "hello world";
    const std::string_view word = first_word(owner);   // valid while owner is alive and unchanged
    assert(word == "hello");
    assert(word.data()[word.size()] == ' ');           // what follows the view is not a terminator

    const std::string copy{word};                      // an explicit copy is null-terminated
    assert(copy.c_str()[copy.size()] == '\0');

    static_assert(std::is_convertible<std::string, std::string_view>::value, "string to view is implicit");
    static_assert(!std::is_convertible<std::string_view, std::string>::value, "view to string is explicit");

    using namespace std::string_view_literals;
    assert("a\0b"sv.size() == 3);                      // a view may contain null characters
}
```

## Converting numbers

| Facility | Since | Locale | Reports failure by | Allocates | Notes |
|---|---|---|---|---|---|
| `std::from_chars` | C++17 | never | return value: `ec` and `ptr` | no | no leading whitespace, no `+` sign, no `0x` prefix; works on a character range, so no terminator needed |
| `std::to_chars` | C++17 | never | return value: `ec == std::errc::value_too_large` | no | writes no terminator; the floating-point form without precision gives the shortest text that parses back to the same value |
| `std::stoi`, `stol`, `stod`, ... | C++11 | uses the C library (`strtol`, `strtod`) | exceptions: `std::invalid_argument`, `std::out_of_range` | may (needs a `std::string`) | skips leading whitespace; stops at the first invalid character without complaint unless you check `pos` |
| `std::to_string` | C++11 | relies on the current C locale until C++26 | n/a | yes | from C++26 specified through `std::format` |
| streams (`>>`, `<<`) | C++98 | the stream's locale | stream state bits (exceptions only if enabled) | may | whitespace handling and formatting depend on stream state |
| `std::format`, `std::print` | C++20, C++23 | only with the `L` option or a locale argument | `std::format_error`; a wrong literal format string is a compile error | `format` returns a string | output only |

`<charconv>` is the choice for machine-readable text (protocols, files, configuration): the result
does not depend on the process locale and no exception or allocation is involved. Always check both
fields of the result: `ec` says whether a number was parsed, `ptr` says where parsing stopped.

The guarantee that `from_chars` recovers exactly the value `to_chars` wrote holds only when both come
from the same implementation (cppreference, `utility/to_chars`). The floating-point overloads arrived
later than the integer ones in every library (cppreference `compiler_support/17`); they compile on the
four configurations tested here.

```cpp
// C++17
#include <cassert>
#include <charconv>
#include <cstddef>
#include <optional>
#include <string_view>
#include <system_error>

// Returns the result instead of writing an output parameter, so a call has no side effect and can
// sit inside assert (which NDEBUG removes together with its argument).
std::optional<int> parse_port(std::string_view text) {
    const char* const first = text.data();
    const char* const last = first + text.size();
    int value = 0;
    const std::from_chars_result result = std::from_chars(first, last, value);
    if (result.ec != std::errc{} || result.ptr != last || value < 1 || value > 65535) {
        return std::nullopt;
    }
    return value;
}

int main() {
    assert(parse_port("8080") == 8080);
    assert(!parse_port(""));              // ec == invalid_argument
    assert(!parse_port("80a"));           // parsed 80, but ptr stopped before the end
    assert(!parse_port(" 80"));           // leading whitespace is not skipped
    assert(!parse_port("+80"));           // a plus sign is not accepted
    assert(!parse_port("99999999999"));   // ec == result_out_of_range

    char buffer[16];
    const std::to_chars_result written = std::to_chars(buffer, buffer + sizeof buffer, 255, 16);
    assert(written.ec == std::errc{});
    assert(std::string_view(buffer, static_cast<std::size_t>(written.ptr - buffer)) == "ff");

    char tiny[2];
    const std::to_chars_result too_long = std::to_chars(tiny, tiny + sizeof tiny, 12345);  // writes: not inside assert
    assert(too_long.ec == std::errc::value_too_large);

    double ratio = 0.0;
    const std::string_view text = "2.5e-1";
    const std::from_chars_result parsed = std::from_chars(text.data(), text.data() + text.size(), ratio);
    assert(parsed.ec == std::errc{} && ratio == 0.25);
}
```

## Formatting: `<format>` (C++20) and `<print>` (C++23)

- `std::format(fmt, args...)` returns a `std::string`. `std::format_to(out, fmt, args...)` writes
  through an output iterator; `std::format_to_n` stops after a given count; `std::formatted_size`
  returns the length.
- The format string of `std::format` must be a constant expression and is checked against the
  argument types at compile time (P2216R3, applied to C++20 as a defect report). A mismatch is a
  compile error, not a run-time surprise as with `printf`.
- A format string known only at run time goes through `std::vformat` with `std::make_format_args`,
  which throws `std::format_error` when the string is invalid. Never pass text from outside as the
  format string of anything.
- Formatting does not use the locale unless the specification has the `L` option or you pass a
  `std::locale`.
- `std::print` and `std::println` (C++23, `<print>`) format straight to `stdout` or a `FILE*` or
  stream.
- Ranges and tuples are formattable from C++23 (`std::format("{}", std::vector{1, 2})` gives
  `[1, 2]`).
- Make your own type formattable by specialising `std::formatter<T>`; do not overload `operator<<`
  only.

```cpp
// C++23
#include <cassert>
#include <format>
#include <iterator>
#include <print>
#include <string>
#include <string_view>
#include <vector>

int main() {
    const std::string line = std::format("{:<6}|{:>5}|{:08.3f}|{:#x}", "id", 42, 3.14159, 255);
    assert(line == "id    |   42|0003.142|0xff");
    assert(std::format("{1} {0}", "world", "hello") == "hello world");

    std::string out;
    std::format_to(std::back_inserter(out), "{}", std::string_view{"view"});   // a view needs no terminator
    assert(out == "view");

    const std::string_view pattern = "{} items";                 // a pattern chosen at run time
    int count = 3;
    assert(std::vformat(pattern, std::make_format_args(count)) == "3 items");

    assert(std::format("{}", std::vector{1, 2, 3}) == "[1, 2, 3]");   // range formatting: C++23
    std::println("{} = {}", "answer", 42);                            // <print>: C++23
}
```

## `optional`, `variant`, `any`, `expected`

| Type | Since | Holds | Empty or error state | Access | Storage |
|---|---|---|---|---|---|
| `std::optional<T>` | C++17 | a `T` or nothing | `std::nullopt` | `*o` (undefined if empty), `o.value()` (throws `std::bad_optional_access`), `o.value_or(d)` | inside the object |
| `std::variant<Ts...>` | C++17 | exactly one of the alternatives | `valueless_by_exception()` after a throwing assignment or `emplace` | `std::get<T>` (throws `std::bad_variant_access`), `std::get_if<T>(&v)` (null if not held), `std::visit` | inside the object; never allocates |
| `std::any` | C++17 | a value of any copy-constructible type | `has_value() == false` | `std::any_cast<T>(a)` (throws `std::bad_any_cast`), `std::any_cast<T>(&a)` (null on mismatch) | may allocate; small objects may be stored inline |
| `std::expected<T, E>` | C++23 | a `T`, or an error `E` | holds the `E` | `*e` (undefined if it holds an error), `e.value()` (throws `std::bad_expected_access<E>`), `e.error()`, `e.value_or(d)` | inside the object; never valueless |

- `optional`, `variant` and `expected` cannot hold references, arrays or `void` (`expected<void, E>`
  is allowed). Use `std::reference_wrapper<T>` or a pointer for an optional reference; the C++26
  draft adds `std::optional<T&>` (`__cpp_lib_optional` `202506L`: libstdc++ 16, libc++ 22).
- A default-constructed `variant` holds its **first** alternative, value-initialised. Put
  `std::monostate` first when no alternative is default-constructible or "nothing yet" is a state.
- `std::visit` with an overload set must handle every alternative, or it does not compile: that is
  the reason to prefer it to a chain of `get_if`.
- `optional` has `and_then`, `transform` and `or_else` from C++23; `expected` has them plus
  `transform_error` (C++23).
- Return `std::optional<T>` for "there may be no result" and `std::expected<T, E>` for "it may fail,
  and the caller needs to know why". Which error strategy a repo uses is its own decision.
- `std::any` discards the type at compile time. Prefer `variant` when the set of types is known.
- In the C++26 draft, `*o` and `*e` on an empty object violate a hardened precondition: a hardened
  implementation stops the program, any other implementation still has undefined behaviour
  (cppreference). Before C++26 they are undefined behaviour everywhere.

```cpp
// C++17
#include <any>
#include <cassert>
#include <map>
#include <optional>
#include <string>
#include <tuple>
#include <utility>
#include <variant>

std::optional<int> find_age(const std::map<std::string, int>& ages, const std::string& name) {
    if (const auto it = ages.find(name); it != ages.end()) {
        return it->second;
    }
    return std::nullopt;
}

struct Circle { double radius; };
struct Square { double side; };
using Shape = std::variant<Circle, Square>;

template <class... Fs> struct overloaded : Fs... { using Fs::operator()...; };
template <class... Fs> overloaded(Fs...) -> overloaded<Fs...>;

double area(const Shape& shape) {
    return std::visit(overloaded{[](const Circle& circle) { return 3.0 * circle.radius * circle.radius; },
                                 [](const Square& square) { return square.side * square.side; }},
                      shape);
}

int main() {
    const std::map<std::string, int> ages{{"ana", 30}};
    assert(find_age(ages, "ana").value_or(-1) == 30);

    const std::optional<int> missing = find_age(ages, "bo");
    assert(!missing && missing.value_or(-1) == -1);
    bool threw = false;
    try {
        (void)missing.value();              // value() checks; *missing would be undefined behaviour
    } catch (const std::bad_optional_access&) {
        threw = true;
    }
    assert(threw);

    Shape shape = Square{2.0};
    assert(area(shape) == 4.0 && std::holds_alternative<Square>(shape));
    assert(std::get_if<Circle>(&shape) == nullptr);
    shape = Circle{1.0};
    assert(shape.index() == 0);

    const std::any box = 7;
    assert(std::any_cast<int>(box) == 7 && std::any_cast<std::string>(&box) == nullptr);

    const std::tuple<int, std::string, double> row{1, "x", 2.5};
    const auto& [id, label, weight] = row;   // structured bindings (C++17): names for the members
    assert(id == 1 && label == "x" && weight == 2.5);

    std::pair<int, int> point{1, 2};
    auto& [x, y] = point;                    // auto& binds to point itself; plain auto would bind to a copy
    x = 10;
    assert(point.first == 10 && y == 2);
}
```

```cpp
// C++23
#include <cassert>
#include <charconv>
#include <expected>
#include <string_view>
#include <system_error>

enum class ParseError { empty, not_a_number, out_of_range };

std::expected<int, ParseError> parse(std::string_view text) {
    if (text.empty()) {
        return std::unexpected(ParseError::empty);
    }
    const char* const last = text.data() + text.size();
    int value = 0;
    const auto [ptr, ec] = std::from_chars(text.data(), last, value);
    if (ec == std::errc::result_out_of_range) {
        return std::unexpected(ParseError::out_of_range);
    }
    if (ec != std::errc{} || ptr != last) {
        return std::unexpected(ParseError::not_a_number);
    }
    return value;
}

int main() {
    const auto doubled = parse("21").transform([](int value) { return value * 2; });
    assert(doubled.has_value() && *doubled == 42);

    const auto failed = parse("x").and_then([](int value) -> std::expected<int, ParseError> { return value + 1; });
    assert(!failed && failed.error() == ParseError::not_a_number);   // the lambda was never called

    assert(parse("").value_or(0) == 0);
    assert(parse("99999999999").error() == ParseError::out_of_range);
}
```

## `tuple`, `pair` and structured bindings

- A structured binding (C++17) names the elements of an array, of a tuple-like type (`pair`, `tuple`,
  `array`), or the public data members of a class. `auto [a, b] = x;` copies `x` and binds to the
  copy; `auto& [a, b] = x;` binds to `x`; `const auto& [a, b] = f();` extends the life of the
  temporary `f()` returns.
- A structured binding is not a variable of its own: before C++20 it cannot be captured by a lambda.
- `std::tie(a, b) = f();` assigns into existing variables (C++11), and `std::tie` of members gives a
  lexicographic comparison in one line.
- A `struct` with named members says more than a `pair` or `tuple` in an interface. Keep `tuple`
  for generic code.
- `std::apply(f, tuple)` calls `f` with the elements as arguments (C++17).

## Function wrappers

| Wrapper | Since | Target must be | Wrapper is | Calling it empty | Owns the target |
|---|---|---|---|---|---|
| `std::function<R(Args...)>` | C++11 | copy-constructible | copyable | throws `std::bad_function_call` | yes; may allocate |
| `std::move_only_function<R(Args...) cv ref noexcept>` | C++23 | constructible (may be move-only) | move-only | undefined behaviour | yes; may allocate |
| `std::copyable_function<...>` | C++26 draft | copy-constructible | copyable | undefined behaviour | yes |
| `std::function_ref<R(Args...) const noexcept>` | C++26 draft | anything callable; it is not copied | trivially copyable | cannot be empty | **no**: it refers to the target, never allocates |
| a template parameter `F&&` or a concept such as `std::invocable` | C++11 / C++20 | anything callable | n/a | n/a | no type erasure at all |

- A lambda that captures a `std::unique_ptr` cannot be stored in a `std::function`; it needs
  `move_only_function`.
- The qualifiers in the signature of `move_only_function` (`const`, `&`, `&&`, `noexcept`) become
  part of its `operator()`.
- A `function_ref` must not outlive the callable it refers to. Use it as a parameter type for a
  callback that is only called before the function returns; do not store it.
- Library support on 2026-11-26, probed again on 2026-11-30: `move_only_function` is in libstdc++
  (12) and MSVC (19.32), not in libc++ 23. `copyable_function` and `function_ref` are in libstdc++ 16
  only.
- "May allocate" has measured limits. On 2026-11-30, with a counting `operator new`:
  `sizeof(std::function<int()>)` was 32 bytes in libstdc++ 16, 48 in libc++ 23 and 64 in the MSVC STL
  19.51, and a callable was stored without allocating up to 16 bytes (libstdc++, and only when
  trivially copyable: a lambda capturing a `std::string` allocated), 24 bytes (libc++) and 48 bytes
  (MSVC). A larger callable allocates when the wrapper is built and again when it is copied. The
  limits of `move_only_function` and a wrapper that never allocates are in
  `.claude/skills/cpp-templates-generic-programming/references/type-erasure.md`.

```cpp
// C++23
#include <cassert>
#include <functional>
#include <memory>
#include <utility>

int apply_twice(const std::function<int(int)>& step, int value) { return step(step(value)); }

int main() {
    assert(apply_twice([](int value) { return value + 1; }, 0) == 2);

    const std::function<int(int)> empty;
    bool threw = false;
    try {
        (void)empty(1);                            // std::function: an empty call throws
    } catch (const std::bad_function_call&) {
        threw = true;
    }
    assert(threw);

    auto owned = std::make_unique<int>(5);
    std::move_only_function<int()> task = [pointer = std::move(owned)] { return *pointer; };
    std::move_only_function<int()> moved = std::move(task);   // movable, not copyable
    assert(moved() == 5);
}
```

This block compiles on GCC 16.2, on Clang 23.1 with libstdc++ 15 and on MSVC 19.51; libc++ 23 has no
`std::move_only_function`.

```cpp
// C++26
#include <cassert>
#include <functional>

int sum_with(std::function_ref<int(int)> step) { return step(1) + step(2); }   // passed by value, owns nothing

int main() {
    const int base = 10;
    assert(sum_with([&base](int value) { return value + base; }) == 23);   // the lambda outlives the call
}
```

This block compiles on GCC 16.2 only (`-std=c++26`).

## Smart pointers in one table

| Type | Since | Ownership | Copy | Create with |
|---|---|---|---|---|
| `std::unique_ptr<T>` | C++11 | one owner | move only | `std::make_unique<T>(...)` (C++14) |
| `std::shared_ptr<T>` | C++11 | shared; destroyed with the last owner | copyable | `std::make_shared<T>(...)` |
| `std::weak_ptr<T>` | C++11 | none; observes a shared object | copyable | from a `shared_ptr`; use `lock()` |

The idioms, with compiled examples, are in `.claude/skills/cpp-modern-idioms/SKILL.md` ("Ownership").
In containers: a container of `unique_ptr` is move-only, and reallocation moves the pointers, never
the objects they own, so pointers to the objects stay valid when the vector grows.

## Sources

Retrieved 2026-11-26.

- cppreference, under `https://en.cppreference.com/w/cpp/`: `string/basic_string`,
  `string/basic_string/basic_string`, `string/basic_string/swap`, `string/basic_string/operator=`,
  `string/basic_string/stol`, `string/basic_string/to_string`, `string/basic_string/starts_with`,
  `string/basic_string/contains`, `string/basic_string_view`,
  `string/basic_string_view/basic_string_view`, `string/basic_string_view/data`,
  `utility/from_chars`, `utility/to_chars`, `utility/format/format`, `utility/format/spec`,
  `io/print`, `io/println`, `utility/optional`, `utility/optional/operator*`,
  `utility/optional/value`, `utility/optional/and_then`, `utility/variant`, `utility/variant/get`,
  `utility/variant/get_if`, `utility/variant/visit2`, `utility/variant/valueless_by_exception`,
  `utility/any`, `utility/any/any_cast`, `utility/expected`, `utility/expected/value`,
  `utility/expected/operator*`, `language/structured_binding`, `utility/functional/function`,
  `utility/functional/move_only_function`, `utility/functional/copyable_function`,
  `utility/functional/function_ref`, `compiler_support/17`, `/23`, `/26`.
- Working draft, `https://eel.is/c++draft/`: `string.require`, `charconv.from.chars`,
  `charconv.to.chars`, `func.wrap.move.general`, `func.wrap.ref.general`, `structure.specifications`
  (hardened preconditions: a terminating semantic in a hardened implementation, undefined behaviour
  otherwise).
- Compiler Explorer, 2026-11-30: string capacity, `sizeof` and allocation counts of `std::string`
  and `std::function` with a counting `operator new` on GCC 16.2, Clang 23.1 with `-stdlib=libc++`
  and MSVC 19.51; feature-test macro probes.
