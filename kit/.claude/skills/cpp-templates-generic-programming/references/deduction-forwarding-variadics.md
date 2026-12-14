# Deduction, forwarding, variadics, CTAD and template parameters

How the compiler finds template arguments, how to pass arguments through a template without changing
their value category, how parameter packs expand, how class templates deduce their own arguments, and
what may be a template argument in each standard. Checked on 2026-11-30 against cppreference
(template argument deduction, `auto`, `decltype`, fold expressions, pack indexing, class template
argument deduction, template parameters) and the working draft at eel.is (`temp.deduct.call`,
`temp.variadic`, `expr.prim.fold`, `dcl.init.list`). Every block was compiled with
`-Wall -Wextra -Wpedantic -Werror` on GCC 16.2 and Clang 23.1 (with libstdc++ and with libc++) and with
`/W4 /WX /permissive-` on MSVC 19.51; blocks with `main` were run on GCC and Clang, and again under
AddressSanitizer and UndefinedBehaviorSanitizer. Exceptions are stated next to the block.

The rules below are the ones that decide what code a template produces, so they decide what runs on a
hot path: a deduced `T` that is a value where a reference was meant is a copy per call; a forwarding
wrapper that loses the rvalue-ness of its argument turns a move into a copy and, for a string or a
vector, into an allocation.

## 1. Template argument deduction from a call

The compiler compares each function parameter type `P` with the argument type `A` and solves for the
template parameters. Three shapes of `P` cover almost every case:

| Parameter | What is deduced | Consequence |
|---|---|---|
| `T` (by value) | `A` with references and top-level `const`/`volatile` removed; arrays and functions decay to pointers | the function receives a copy (or a move); the array bound is lost |
| `T&` or `const T&` | `A` without the reference; `const` on the argument stays part of `T` for `T&`; arrays keep their bound | an rvalue cannot bind to `T&`; `const T&` binds to everything |
| `T&&` where `T` is a parameter of this function template (a **forwarding reference**) | an lvalue of type `X` deduces `T = X&`; an rvalue deduces `T = X` | the parameter is `X&` or `X&&` after reference collapsing; `std::forward<T>` restores the category |

`T&&` is a forwarding reference only when `T` is a cv-unqualified template parameter of the function
template being called. `const T&&` is a plain rvalue reference, and so is `T&&` in a member function of
a class template whose `T` belongs to the class: the class's `T` is already fixed when the member is
called. During class template argument deduction (C++17), a class template parameter is never a
forwarding reference either. `auto&&` follows the same rule as `T&&`.

```cpp
// C++20
#include <initializer_list>
#include <type_traits>

// Each function reports, through its return type, what T was deduced as.
template <class T> std::type_identity<T> by_value(T);
template <class T> std::type_identity<T> by_lvalue_ref(T&);
template <class T> std::type_identity<T> by_forwarding_ref(T&&);

template <class Call>
using deduced = typename Call::type;

int main() {
    const int answer = 42;
    const int& alias = answer;
    int buffer[4] = {};

    // By value: references and top-level const are dropped, arrays decay.
    static_assert(std::is_same_v<deduced<decltype(by_value(alias))>, int>);
    static_assert(std::is_same_v<deduced<decltype(by_value(buffer))>, int*>);

    // By lvalue reference: const is kept, the array keeps its bound.
    static_assert(std::is_same_v<deduced<decltype(by_lvalue_ref(answer))>, const int>);
    static_assert(std::is_same_v<deduced<decltype(by_lvalue_ref(buffer))>, int[4]>);

    // Forwarding reference: an lvalue gives T = X&, an rvalue gives T = X.
    static_assert(std::is_same_v<deduced<decltype(by_forwarding_ref(answer))>, const int&>);
    static_assert(std::is_same_v<deduced<decltype(by_forwarding_ref(7))>, int>);

    // auto uses the same rules, with one exception for braces (N3922, a defect report against C++11).
    auto list = {1, 2};  // copy-list-initialization: std::initializer_list<int>
    auto single{1};      // direct-list-initialization of one element: int
    static_assert(std::is_same_v<decltype(list), std::initializer_list<int>>);
    static_assert(std::is_same_v<decltype(single), int>);
    return single - 1;
}
```

### Where deduction does not look

A template parameter that appears only in a **non-deduced context** must be given explicitly or
deduced from another parameter. The ones met in practice:

- the part left of `::` in a qualified name: from `typename Container<T>::iterator` the compiler cannot
  recover `T` (many `T` could have the same iterator type);
- an expression that uses the parameter in a sub-expression: `Array<N + 1>` never deduces `N` (there
  is no equation solving);
- the operand of `decltype`, a type constraint (C++20), a pack-indexing expression or a splice (C++26
  draft);
- a braced list for a parameter that is not `std::initializer_list<T>` or a reference to an array;
- an overload set, or a set that contains a function template, as the argument.

Use a non-deduced context on purpose to stop one parameter from taking part in deduction:
`std::type_identity_t<T>` (C++20; a one-line alias before that) makes `clamp_to(T value,
std::type_identity_t<T> limit)` deduce `T` from `value` alone, so `clamp_to(level, 100)` with a
`std::int64_t level` no longer fails with "conflicting types".

### `decltype` and `decltype(auto)`

`decltype(name)` is the declared type of the name; `decltype(expression)` adds `&` for an lvalue
expression and `&&` for an xvalue. `decltype((x))` is therefore `int&` for an `int x`. That
difference matters in `decltype(auto)` (C++14), which deduces with the `decltype` rules and is how a
forwarding wrapper returns exactly what the wrapped call returns, references included.

```cpp
// C++17
#include <functional>
#include <type_traits>
#include <utility>
#include <vector>

// Returns exactly what the call returns: a reference stays a reference.
template <class F, class... Args>
decltype(auto) call_through(F&& f, Args&&... args) {
    return std::invoke(std::forward<F>(f), std::forward<Args>(args)...);
}

struct Book {
    std::vector<int> levels{1, 2, 3};
    int& top() { return levels.front(); }
};

int main() {
    Book book;
    // decltype(auto) keeps int&; plain auto would return a copy of the element.
    static_assert(std::is_same_v<decltype(call_through(&Book::top, book)), int&>);
    call_through(&Book::top, book) = 10;
    return book.levels.front() == 10 ? 0 : 1;
}
```

`decltype(auto)` on a function whose `return` names a local in parentheses (`return (local);`)
returns a reference to that local, which dangles. GCC 16.2 (`-Wreturn-local-addr`), Clang 23.1
(`-Wreturn-stack-address`) and MSVC 19.51 (C4172) warn about it by default, in a function and in a
lambda; keep those warnings errors.

## 2. Perfect forwarding

`std::forward<T>(x)` casts `x` back to the value category its argument had: to `X&&` when `T` was
deduced as `X`, to `X&` when `T` was `X&`. `std::move(x)` always casts to an rvalue. Use `forward` on
forwarding references, `move` on rvalue references, and each of them **once**: after the first
forward of an rvalue, the object may have been moved from.

Reference collapsing makes it work: an lvalue reference to anything is an lvalue reference
(`X& &`, `X& &&`, `X&& &` all become `X&`), and only `X&& &&` stays `X&&`. It applies in template
instantiation, `auto`, `typedef`/`using` and `decltype`.

A forwarding constructor competes with the copy constructor. For a non-const lvalue of the class
itself, `Name(S&&)` with `S = Name&` is an exact match, better than `Name(const Name&)`, so an
unconstrained forwarding constructor is chosen for copies and fails or, worse, compiles into the
wrong thing. Constrain it:

```cpp
// C++20
#include <concepts>
#include <string>
#include <type_traits>
#include <utility>

class Symbol {
public:
    // Without the first constraint, Symbol copy{some_non_const_symbol} would pick this template.
    template <class S>
        requires(!std::same_as<std::remove_cvref_t<S>, Symbol>) && std::constructible_from<std::string, S>
    explicit Symbol(S&& text) : text_(std::forward<S>(text)) {}

    const std::string& text() const { return text_; }

private:
    std::string text_;
};

int main() {
    Symbol first{"XLON:VOD"};
    Symbol copy{first};                 // the copy constructor, not the template
    std::string venue = "XNAS:AAPL";
    Symbol moved{std::move(venue)};     // the string's buffer is moved, not copied
    return (copy.text() == "XLON:VOD" && moved.text() == "XNAS:AAPL") ? 0 : 1;
}
```

The C++17 spelling of the same constraint is an `std::enable_if_t` in the template parameter list
(`references/constraints.md`, section 1). C++11 and C++14 need `typename std::enable_if<...>::type`.

### Arguments that do not forward

Forwarding works through deduction, so an argument that has no deducible type, or the wrong one,
fails where the direct call would have compiled:

| Argument | Why it fails | Write instead |
|---|---|---|
| a braced list `{1, 2, 3}` | a braced list has no type; `T&&` cannot deduce from it | name the type: `std::vector<int>{1, 2, 3}`, or an `auto list = {…}` variable when the target takes an `initializer_list` |
| `0` or `NULL` as a null pointer | deduces `int` (or an integer type), which does not convert to a pointer | `nullptr` |
| the name of an overloaded function or of a function template | an overload set has no type | `static_cast<int (*)(int)>(scale)`, or wrap it in a lambda |
| a bit-field | a non-const reference cannot bind to a bit-field | copy it into a local first: `auto length = header.length;` |
| `static const int limit = 8;` declared in a class and never defined | binding a reference odr-uses it, so a definition is needed at link time | `static constexpr` (implicitly `inline` since C++17) or `inline static const` |

```cpp
// C++17
#include <cstdint>
#include <utility>

struct Header {
    std::uint32_t version : 4;
    std::uint32_t length : 28;
};

int scale(int v) { return v * 2; }
double scale(double v) { return v * 2.0; }

bool is_null(const int* p) { return p == nullptr; }

template <class F, class... Args>
decltype(auto) forward_call(F&& f, Args&&... args) {
    return std::forward<F>(f)(std::forward<Args>(args)...);
}

struct Limits {
    static constexpr int depth = 8;  // implicitly inline since C++17: no out-of-class definition needed
};

int main() {
    const Header header{1, 512};

    // forward_call(is_null, 0) does not compile: 0 deduces as int.
    const bool null_ok = forward_call(is_null, nullptr);

    // forward_call(scale, 2) does not compile: scale names two functions.
    const int doubled = forward_call(static_cast<int (*)(int)>(scale), 2);

    // forward_call(scale, header.length) does not compile: a reference cannot bind to a bit-field.
    const int length = static_cast<int>(header.length);
    const int scaled = forward_call([](int v) { return scale(v); }, length);

    const int depth = forward_call([](const int& v) { return v; }, Limits::depth);

    return (null_ok && doubled == 4 && scaled == 1024 && depth == 8) ? 0 : 1;
}
```

## 3. Variadic templates and fold expressions

A **pack expansion** `pattern...` repeats `pattern` once per element; it is allowed in function
argument lists, template argument lists, initializer lists, base-class lists, `using` declarations
(C++17), lambda captures and, since C++17, fold expressions. `sizeof...(pack)` is the element count
as a constant.

Fold expressions (C++17) reduce a pack over a binary operator without recursion:

| Form | Expands to | Empty pack |
|---|---|---|
| `(pack op ...)` unary right | `p1 op (… op (pN-1 op pN))` | ill-formed, except for `&&` (`true`), `\|\|` (`false`) and `,` (`void()`) |
| `(... op pack)` unary left | `((p1 op p2) op …) op pN` | same as above |
| `(pack op ... op init)` binary right | `p1 op (… op (pN op init))` | `init` |
| `(init op ... op pack)` binary left | `((init op p1) op …) op pN` | `init` |

Evaluation order is the operator's own: `&&`, `||` and `,` evaluate left to right and short-circuit
where the operator does, so a comma fold is the standard way to run a statement once per element in
order. A pack expanded into the arguments of a function call has **no** defined order (function
arguments are indeterminately sequenced); expanded inside a braced initializer list it is evaluated
left to right (`dcl.init.list`).

```cpp
// C++20
#include <cstddef>
#include <cstdint>
#include <string>
#include <type_traits>
#include <utility>

// Binary fold: defined for an empty pack.
template <class... Ts>
constexpr auto total(Ts... values) {
    return (values + ... + 0);
}

// Unary fold over &&: true for an empty pack.
template <class... Ts>
inline constexpr bool all_trivially_copyable = (std::is_trivially_copyable_v<Ts> && ...);

// Comma fold: one call per argument, left to right.
template <class Sink, class... Fields>
void write_fields(Sink& sink, const Fields&... fields) {
    (sink.put(fields), ...);
}

// C++20: a pack in an init-capture moves every argument into the closure once.
template <class F, class... Args>
auto bind_all(F f, Args&&... args) {
    return [f = std::move(f), ... captured = std::forward<Args>(args)]() mutable {
        return f(captured...);
    };
}

struct Recorder {
    std::string out;
    void put(int v) { out += std::to_string(v) + ';'; }
    void put(const std::string& s) { out += s + ';'; }
};

static_assert(total() == 0);
static_assert(total(1, 2, 3) == 6);
static_assert(all_trivially_copyable<>);
static_assert(all_trivially_copyable<int, double, std::uint64_t>);
static_assert(!all_trivially_copyable<int, std::string>);

int main() {
    Recorder rec;
    write_fields(rec, 7, std::string{"BUY"}, 100);
    auto task = bind_all([](const std::string& side, int qty) { return side.size() + static_cast<std::size_t>(qty); },
                         std::string{"SELL"}, 5);
    return (rec.out == "7;BUY;100;" && task() == 9) ? 0 : 1;
}
```

Before C++17 the same reductions needed recursion (one instantiation per element, see
`references/compile-cost-and-diagnostics.md`) or the array-initializer trick
`int expand[] = {0, (f(args), 0)...};`. Prefer the fold in any code that builds as C++17.

### Pack indexing (C++26 draft)

`Ts...[I]` names the `I`-th type of a type pack and `args...[I]` the `I`-th element of a function
parameter pack, where `I` is a constant expression. It replaces `std::tuple_element_t<I,
std::tuple<Ts...>>` (which instantiates `std::tuple` for nothing) and the recursive "drop the first
element" helpers. Support on 2026-11-30: GCC 15 and later, Clang 19 and later (`__cpp_pack_indexing`
is `202311L` on GCC 16.2 and Clang 23.1); MSVC 19.51 with `/std:c++latest` does not define the macro.
Indexing a pack of template names (P3670R4) is listed by GCC under C++29, not C++26.

```cpp
// C++26
#include <cstddef>
#include <tuple>
#include <type_traits>

#if defined(__cpp_pack_indexing) && __cpp_pack_indexing >= 202311L
template <std::size_t I, class... Ts>
using nth_type = Ts...[I];

template <std::size_t I, class... Ts>
constexpr auto& nth_ref(Ts&... args) {
    return args...[I];
}
#else
// Fallback for compilers without pack indexing.
template <std::size_t I, class... Ts>
using nth_type = std::tuple_element_t<I, std::tuple<Ts...>>;

template <std::size_t I, class... Ts>
constexpr auto& nth_ref(Ts&... args) {
    return std::get<I>(std::tie(args...));
}
#endif

inline constexpr int first = 1;
inline constexpr int second = 2;
inline constexpr int third = 3;

static_assert(std::is_same_v<nth_type<1, char, double, int>, double>);
static_assert(nth_ref<2>(first, second, third) == 3);

int main() {
    int a = 1;
    int b = 2;
    nth_ref<1>(a, b) = 20;  // a reference to the caller's b in both branches
    return b == 20 ? 0 : 1;
}
```

On MSVC 19.51 the fallback branch is taken. In the fallback, `std::tie(args...)` holds lvalue
references, so `std::get<I>` of it returns a reference to the caller's argument, not into the
temporary tuple, and returning it is safe. The function takes lvalue references only: what a
pack-indexing expression may bind to when it names a forwarding-reference parameter is where the
compilers disagreed in a test (`return args...[I];` from a function returning `int&&`: GCC 16.2
accepted it, Clang 23.1 rejected it), so keep such code simple.

## 4. Class template argument deduction (C++17)

CTAD deduces a class template's arguments from a constructor call: `std::pair p{1, 2.0}`,
`std::array a{1, 2, 3}`, `std::lock_guard lock{mutex}`. The compiler forms one candidate function per
constructor plus one per **deduction guide**, and a **copy deduction candidate** that prefers
"same template, copy it" whenever the argument is already a specialisation of the template.

| Rule | Standard | Example |
|---|---|---|
| CTAD from constructors and user deduction guides | C++17 | `template <class C> Span(const C&) -> Span<typename C::value_type>;` |
| copy deduction is preferred | C++17 | `std::optional o{std::optional{1}}` is `optional<int>`, not `optional<optional<int>>` |
| aggregates deduce without a guide | C++20 | `Point p{1.0, 2.0}` for `template <class T> struct Point { T x, y; };` |
| CTAD through alias templates | C++20 | `template <class T> using Vec = std::vector<T>; Vec v{1, 2};` (Clang's status page: Clang 19, partial, with the feature macro not yet updated; Clang 23.1 accepted the example while reporting `__cpp_deduction_guides` as `201703L`) |
| CTAD from inherited constructors | C++23 | GCC 14, MSVC 19.51 (`.claude/skills/cpp-standards/references/cpp23.md`); not Clang 23.1 |

```cpp
// C++20
#include <cstddef>
#include <optional>
#include <string_view>
#include <type_traits>
#include <vector>

// A non-owning view with a deduction guide: Span{v} deduces the element type from the container.
template <class T>
class Span {
public:
    Span(const T* data, std::size_t size) : data_(data), size_(size) {}
    template <class Container>
    explicit Span(const Container& c) : data_(c.data()), size_(c.size()) {}
    std::size_t size() const { return size_; }
    const T& operator[](std::size_t i) const { return data_[i]; }

private:
    const T* data_;
    std::size_t size_;
};
template <class Container>
Span(const Container&) -> Span<typename Container::value_type>;

// An aggregate deduces its arguments without a guide (C++20).
template <class Price, class Quantity>
struct Level {
    Price price;
    Quantity quantity;
};

int main() {
    const std::vector<double> prices{100.25, 100.5};
    const Span view{prices};
    static_assert(std::is_same_v<decltype(view), const Span<double>>);

    const Level level{100.25, 300};
    static_assert(std::is_same_v<decltype(level), const Level<double, int>>);

    // The copy deduction candidate wins: this is optional<int>, not optional<optional<int>>.
    const std::optional inner{1};
    const std::optional outer{inner};
    static_assert(std::is_same_v<decltype(outer), const std::optional<int>>);

    return (view.size() == 2 && level.quantity == 300 && outer.value() == 1) ? 0 : 1;
}
```

Rules:

- Write a deduction guide whenever a constructor template cannot tell the compiler the class's
  parameter (the `Span` case above), and check what CTAD deduces in a `static_assert` in a test.
- A string literal deduces `const char*`, not `std::string`: `std::vector names{"a", "b"}` is a vector
  of pointers. Use `std::string_view` or `std::string` literals (`"a"sv`, `"a"s`).
- GCC's `-Wctad-maybe-unsupported` warns when CTAD is performed on a type with no explicitly written
  deduction guide, which catches a class whose author never intended CTAD.

## 5. Template parameters that are values

| Kind | Standard | Notes |
|---|---|---|
| integral, enumeration, pointer, pointer to member, lvalue reference, `std::nullptr_t` | C++98/C++11 | a pointer argument cannot point to a string literal; before C++20 it also cannot point to a subobject such as an array element (`&table[1]` is rejected by GCC 16.2, Clang 23.1 and MSVC 19.51 in C++17 mode and accepted in C++20 mode) |
| `auto` and `decltype(auto)` placeholders | C++17 | the type is deduced from the argument as in `auto x = arg;`; each element of an `auto...` pack deduces independently |
| class types and floating-point types (structural types) | C++20 | `__cpp_nontype_template_args` `201911L`; GCC 16.2 and MSVC 19.51 report it, Clang 23.1 reports `201411L` while accepting the examples below |
| `std::meta::info` is structural; the parameter kind is renamed "constant template parameter" | C++26 draft | the rename (from P2841) changes no meaning |

A **structural type** is a scalar type, an lvalue reference, a capture-less lambda's closure type, or a
literal class whose bases and non-static data members are all public, not `mutable`, and themselves of
structural type (or arrays of one). Two class-type arguments are the same argument when all their
members are the same, member by member. A floating-point argument compares by value representation
in this sense, so `+0.0` and `-0.0` give different specialisations.

```cpp
// C++20
#include <algorithm>
#include <cstddef>
#include <string_view>
#include <type_traits>

// A literal string as a template argument: the class copies the characters at compile time.
template <std::size_t N>
struct FixedString {
    char text[N]{};
    constexpr FixedString(const char (&s)[N]) { std::copy_n(s, N, text); }
    constexpr std::string_view view() const { return {text, N - 1}; }
};

// One parameter of class type, one auto parameter whose type is deduced from the argument.
template <FixedString Key, auto Default>
struct Setting {
    static constexpr std::string_view key = Key.view();
    static constexpr auto fallback = Default;
};

template <double Factor>
constexpr double apply_scale(double value) {
    return value * Factor;
}

using BookDepth = Setting<"book.depth", 10>;
using SpinLimit = Setting<"spin.limit", 4096U>;

static_assert(BookDepth::key == "book.depth");
static_assert(std::is_same_v<decltype(BookDepth::fallback), const int>);
static_assert(std::is_same_v<decltype(SpinLimit::fallback), const unsigned>);
static_assert(apply_scale<0.5>(8.0) == 4.0);

int main() {
    return BookDepth::fallback == 10 ? 0 : 1;
}
```

Hot-path use: a value template parameter is a constant in the generated code. A buffer size, a mask
or a scale factor that is a template argument folds into immediate operands and lets the optimiser
unroll and vectorise; the cost is one instantiation per distinct value, so keep the set of values
small and visible (`references/compile-cost-and-diagnostics.md`).

## Sources

All retrieved 2026-11-30.

- https://en.cppreference.com/w/cpp/language/template_argument_deduction (forwarding references,
  adjustments, non-deduced contexts, N3922 defect report), `language/auto`, `language/decltype`,
  `language/reference` (reference collapsing), `language/fold`, `language/pack_indexing`,
  `language/class_template_argument_deduction`, `language/template_parameters` (structural types,
  template-argument-equivalence, the C++26 rename), `utility/forward`, `types/type_identity`
- https://eel.is/c++draft/temp.deduct.call, `temp.variadic`, `expr.prim.fold`, `dcl.init.list`
  (left-to-right evaluation in a braced list), `class.static.data` and `dcl.constexpr` (implicitly
  inline `constexpr` static members)
- https://gcc.gnu.org/projects/cxx-status.html (pack indexing GCC 15; P3670R4 listed under C++29),
  https://en.cppreference.com/w/cpp/compiler_support/26 (pack indexing: GCC 15, Clang 19)
- https://gcc.gnu.org/onlinedocs/gcc/C_002b_002b-Dialect-Options.html (`-Wctad-maybe-unsupported`),
  https://clang.llvm.org/cxx_status.html (P1814R0 alias CTAD: Clang 19, partial; P2662 pack indexing: Clang 19)
- Compiler Explorer, 2026-11-30: feature-test macro probes on GCC 16.2, Clang 23.1 and MSVC 19.51
  (`/std:c++latest`), and the builds of every block above
