# Constraining templates: SFINAE, `enable_if`, detection, concepts

How to say which template arguments a template accepts, from the C++11 tools to C++20 concepts, how
the compiler orders constrained overloads, and what each choice does to the error a user sees.
Checked on 2026-11-30 against cppreference (SFINAE, `std::enable_if`, `std::void_t`, constraints and
concepts, requires-expressions) and the working draft at eel.is (`temp.deduct`, `temp.constr.atomic`,
`temp.constr.order`). Every block was compiled with warnings as errors on GCC 16.2, Clang 23.1
(libstdc++ and libc++) and MSVC 19.51, run on GCC and Clang, and run again under ASan and UBSan. The
diagnostics quoted were produced on Compiler Explorer on 2026-11-30.

Constraints cost nothing at run time; they are checked during overload resolution. Use the idiom of
the standard the repository builds with (`.claude/rules/cpp/cpp-standard.md`): concepts in C++20 code,
`enable_if` and `void_t` below it.

## 1. SFINAE and `std::enable_if` (C++11 to C++17)

**Substitution failure is not an error**: when substituting deduced or explicit template arguments
into a function template's **signature** produces an invalid type or expression, that template is
dropped from the overload set instead of causing an error. Only the immediate context counts: the
function type, its template parameter types and its `explicit` specifier. An error that appears while
instantiating something else (a class template's body, a default member initialiser, a lambda body,
the function's own body) is a hard error.

`std::enable_if_t<Cond, T>` (C++14 alias; `typename std::enable_if<Cond, T>::type` in C++11) is `T`
when `Cond` is true and has no `type` otherwise. Where to put it:

| Placement | Example | Verdict |
|---|---|---|
| non-type template parameter | `template <class C, std::enable_if_t<cond<C>, int> = 0>` | preferred: works for constructors and operators, and two overloads with opposite conditions are distinct templates |
| return type | `template <class C> std::enable_if_t<cond<C>, void> f(C&)` | fine for ordinary functions; not possible for constructors |
| extra defaulted function parameter | `void f(C&, std::enable_if_t<cond<C>>* = nullptr)` | changes the function's arity; avoid |
| defaulted **type** template parameter | `template <class C, class = std::enable_if_t<cond<C>>>` | only for one overload: two templates that differ only in a default template argument are the **same** template declared twice, a compile error on all three compilers |

**Detection** with `std::void_t` (C++17; a one-line alias before that): a partial specialisation whose
argument is `std::void_t<expression-types...>` is chosen only when every type in it is valid.
`std::experimental::is_detected` (Library Fundamentals TS v2) packages the idiom but is not in the
standard. In C++20 a requires-expression replaces both.

```cpp
// C++17
#include <cstddef>
#include <deque>
#include <type_traits>
#include <utility>
#include <vector>

// Detection: true when c.reserve(n) is a valid expression for a C lvalue.
template <class C, class = void>
struct has_reserve : std::false_type {};

template <class C>
struct has_reserve<C, std::void_t<decltype(std::declval<C&>().reserve(std::size_t{}))>> : std::true_type {};

template <class C>
inline constexpr bool has_reserve_v = has_reserve<C>::value;

// Two overloads selected by enable_if in a non-type template parameter.
template <class C, std::enable_if_t<has_reserve_v<C>, int> = 0>
void prepare(C& c, std::size_t n) {
    c.reserve(n);
}

template <class C, std::enable_if_t<!has_reserve_v<C>, int> = 0>
void prepare(C&, std::size_t) {}

// Since C++17 one function with if constexpr is usually clearer: the discarded branch of a
// template is not instantiated.
template <class C>
void prepare_v2(C& c, std::size_t n) {
    if constexpr (has_reserve_v<C>) {
        c.reserve(n);
    }
}

static_assert(has_reserve_v<std::vector<int>>);
static_assert(!has_reserve_v<std::deque<int>>);

int main() {
    std::vector<int> v;
    std::deque<int> d;
    prepare(v, 64);
    prepare(d, 64);
    prepare_v2(v, 128);
    prepare_v2(d, 128);
    return v.capacity() >= 128 ? 0 : 1;
}
```

## 2. Concepts and requires (C++20)

A **concept** is a named, compile-time predicate on template arguments:
`template <class T> concept Name = constraint-expression;`. A **requires-expression** tests whether
expressions and types are valid:

| Requirement | Form | Checks |
|---|---|---|
| simple | `c.clear();` | the expression is valid (not evaluated) |
| type | `typename C::value_type;` | the type exists |
| compound | `{ c.size() } noexcept -> std::convertible_to<std::size_t>;` | the expression is valid, optionally does not throw, and its type (as `decltype((expr))`) satisfies the concept |
| nested | `requires sizeof(typename C::value_type) <= 8;` | a further constant boolean condition |

A constraint can be attached in four places: a `requires` clause after the template parameter list, a
constrained parameter (`template <std::integral T>`), a trailing `requires` clause after the
declarator, and an abbreviated function template (`void f(std::integral auto x)`, where every `auto`
is a separate template parameter). Non-template members of a class template can also carry a trailing
`requires` clause, which is how a wrapper is trivially copyable or trivially destructible exactly when
its element is (P0848, signalled by `__cpp_concepts` `202002L`: GCC 10 per the kit's C++20
reference, Clang 19 per Clang's status page; MSVC 19.51 reports `202002L`).

```cpp
// C++20
#include <concepts>
#include <cstddef>
#include <cstdint>
#include <list>
#include <string>
#include <type_traits>
#include <utility>
#include <vector>

template <class C>
concept Sequence = requires(C& c, const C& cc) {
    typename C::value_type;
    { cc.size() } noexcept -> std::convertible_to<std::size_t>;
    c.clear();
};

// Refines Sequence: every type that satisfies ReservableSequence satisfies Sequence, and the
// compiler can see that because ReservableSequence is written in terms of Sequence.
template <class C>
concept ReservableSequence = Sequence<C> && requires(C& c, std::size_t n) { c.reserve(n); };

template <Sequence C>
constexpr int prepare(C& c, std::size_t) {
    c.clear();
    return 1;
}

template <ReservableSequence C>  // more constrained: chosen when both match
constexpr int prepare(C& c, std::size_t n) {
    c.clear();
    c.reserve(n);
    return 2;
}

// A wrapper whose destructor is trivial exactly when T's is: the constrained, defaulted
// destructor is selected for trivially destructible T, the user-provided one otherwise.
template <class T>
class Slot {
public:
    explicit Slot(T value) : value_(std::move(value)) {}
    ~Slot() requires std::is_trivially_destructible_v<T> = default;
    ~Slot() { value_.~T(); }  // ends the lifetime of the member the constructor started

private:
    union {
        T value_;
    };
};

static_assert(std::is_trivially_destructible_v<Slot<std::uint64_t>>);
static_assert(!std::is_trivially_destructible_v<Slot<std::string>>);

int main() {
    std::vector<int> v{1, 2, 3};
    std::list<int> l{1, 2, 3};
    const int chosen_vector = prepare(v, 64);  // ReservableSequence overload
    const int chosen_list = prepare(l, 64);    // Sequence overload
    Slot<std::string> name{"venue"};
    return (chosen_vector == 2 && chosen_list == 1 && v.capacity() >= 64) ? 0 : 1;
}
```

### How constrained overloads are ordered

When two candidates are otherwise equally good, the one whose constraints **subsume** the other's
wins. Subsumption is decided on the **normal form**: concept-ids are expanded, `&&` and `||` are kept,
and every other expression is an **atomic constraint**. Two atomic constraints are the same only if
they come from the **same expression in the source** with equivalent parameter mappings; types and
expressions are not compared for meaning, so `N > 0` does not subsume `N >= 0`.

Consequences, each confirmed with GCC 16.2, Clang 23.1 and MSVC 19.51 on 2026-11-30:

- Two overloads constrained with `requires std::is_floating_point_v<T>` and
  `requires std::is_floating_point_v<T> && Small<T>` are **ambiguous**: the two `is_floating_point_v`
  expressions are written in two places. Wrap the trait in a named concept and use it in both.
- `!std::integral<T>` is one atomic constraint as a whole; it is not decomposed. Two overloads that
  both write `!std::integral<T>` are ambiguous for the same reason. `concept NotIntegral =
  !std::integral<T>;` used in both fixes it.
- After substitution, an atomic constraint must be a constant expression of type `bool` exactly; a
  value of a class type with a `constexpr operator bool` is not converted.

Write constraints as named concepts built from other named concepts. That makes subsumption work and
puts the concept's name into the diagnostic.

### Satisfaction must not change

If the same atomic constraint with the same template arguments is satisfied at one point of the
program and not at another, the program is ill-formed with no diagnostic required
(`temp.constr.atomic`). Compilers cache the first answer. A concept that checks for an ADL function
(`adl_encodable<app::Order>` in `references/lookup-and-customisation.md`) must therefore never be
evaluated for a type before that type's overload is declared: declare customisations next to the
type, in its header.

## 3. What the user sees: diagnostics

The same function, called with a `std::vector<std::string>` where an arithmetic element type is
required, written three ways (`-std=c++20`, Compiler Explorer, 2026-11-30):

| Version | GCC 16.2 | Clang 23.1 |
|---|---|---|
| unconstrained template | error inside the body: "no match for 'operator+='", plus a "required from here" trail | "invalid operands to binary expression", then "in instantiation of function template specialization" |
| `enable_if_t<std::is_arithmetic_v<typename Range::value_type>, int> = 0` | "no matching function", then "no type named 'type' in 'struct std::enable_if<false, int>'" | "candidate template ignored: requirement 'std::is_arithmetic_v<std::basic_string<char, …>>' was not satisfied" |
| `template <std::ranges::sized_range Range> requires Arithmetic<std::ranges::range_value_t<Range>>` | "constraints not satisfied", "required for the satisfaction of 'Arithmetic<…>'", "the expression 'is_arithmetic_v<T> [with T = …]' evaluated to 'false'" | "constraints not satisfied", "because 'std::is_arithmetic_v<std::basic_string<char>>' evaluated to false" |

The unconstrained version fails deep inside the implementation, and in a real library the error
appears below several layers of internal calls. The constrained versions fail at the call and name
the unmet requirement; the concept version also names the concept. GCC shows nested concept failures
one level deep by default; `-fconcepts-diagnostics-depth=<n>` (default 1) shows more.

Rules:

- Constrain every template that is part of an interface. The first diagnostic should be at the
  user's call, naming what was wrong.
- Do not repeat the body's requirements exhaustively. Constrain on what defines the abstraction
  (a range of arithmetic values), not on every expression the body happens to use.
- Use `static_assert(Concept<Type>)` in tests and next to a type that must model a concept: the
  check runs where the type is defined, not at a distant use.

## Sources

All retrieved 2026-11-30.

- https://en.cppreference.com/w/cpp/language/sfinae, https://en.cppreference.com/w/cpp/types/enable_if
  (default template arguments are not part of function template equivalence),
  https://en.cppreference.com/w/cpp/types/void_t,
  https://en.cppreference.com/w/cpp/experimental/is_detected,
  https://en.cppreference.com/w/cpp/language/constraints (atomic constraints, identity, exactly
  `bool`, subsumption), https://en.cppreference.com/w/cpp/language/requires,
  https://en.cppreference.com/w/cpp/language/function_template (abbreviated templates)
- https://eel.is/c++draft/temp.deduct (immediate context), `temp.constr.atomic` (constant
  expression of type `bool`; different satisfaction results are ill-formed, no diagnostic required),
  `temp.constr.order`, `temp.constr.normal`
- https://gcc.gnu.org/onlinedocs/gcc/C_002b_002b-Dialect-Options.html (`-fconcepts-diagnostics-depth`,
  default 1)
- `.claude/skills/cpp-standards/references/cpp20.md` (compiler versions for concepts and P0848),
  https://clang.llvm.org/cxx_status.html (P0848R3: Clang 19)
- Compiler Explorer, 2026-11-30: the builds of every block, the ambiguity tests and the diagnostics
  quoted in section 3
