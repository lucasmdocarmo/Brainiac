# Name lookup, ADL and customisation points

Which function a call inside a template reaches is decided by two lookups at two moments, and every
customisation mechanism in C++ (traits, ADL overloads, customisation point objects, `tag_invoke`,
member functions) is a way of steering them. Checked on 2026-11-30 against cppreference (dependent
names, ADL, customisation point objects, algorithm function objects, `std::ranges::swap`), the
working draft at eel.is (`temp.res`, `temp.dep.candidate`, `basic.lookup.argdep`, `namespace.std`,
`exec.recv`), Microsoft Learn (`/Zc:twoPhase-`, `/permissive-`) and WG21 paper P2855R1. Every block
was compiled with warnings as errors on GCC 16.2, Clang 23.1 (libstdc++ and libc++) and MSVC 19.51
(`/permissive-`), run on GCC and Clang, and run again under ASan and UBSan.

None of this costs anything at run time: lookup and overload resolution happen in the compiler, and a
customisation point object's call operator is an inline function. What it costs is correctness (the
call silently binds to another function) and compile time (large overload sets are expensive to
resolve, `references/compile-cost-and-diagnostics.md`).

## 1. Two-phase lookup

A name in a template is either **non-dependent** (it does not involve a template parameter) or
**dependent**. Non-dependent names are looked up and bound where the template is defined, and the
binding holds even if a better match is declared later. A dependent function call is resolved at
instantiation: ordinary unqualified lookup sees only declarations visible at the template's
definition, while argument-dependent lookup (ADL) also sees declarations visible where the template
is instantiated.

```cpp
// C++17
#include <string_view>

namespace app {
struct Price {
    long ticks;
};
}  // namespace app

std::string_view describe(long) { return "long"; }

template <class T>
std::string_view describe_value(const T& value) {
    return describe(value);  // dependent: ordinary lookup here, ADL at instantiation
}

// Declared after the template: ordinary lookup inside describe_value never sees it.
std::string_view describe(int) { return "int"; }

namespace app {
// Also declared after the template, but in the argument's namespace: ADL finds it.
std::string_view describe(const Price&) { return "Price"; }
}  // namespace app

int main() {
    const std::string_view for_int = describe_value(42);              // "long"
    const std::string_view for_price = describe_value(app::Price{7});  // "Price"
    return (for_int == "long" && for_price == "Price") ? 0 : 1;
}
```

GCC and Clang implement two-phase lookup. MSVC implements it under `/permissive-` (Visual Studio 2017
15.3 and later), which `/std:c++20` and later imply; without `/permissive-`, or with
`/Zc:twoPhase-`, MSVC parses a template body only at instantiation, so the call above would pick
`describe(int)` and syntax errors in templates that are never instantiated go unreported. Code that
compiles only in that mode is not portable; build with `/permissive-`.

### Dependent names: `typename`, `template`, `this->`

| Situation | What to write | Why |
|---|---|---|
| a type nested in a dependent type, in a context where an expression could also appear | `typename C::value_type v{};` | without it the compiler parses `C::value_type` as a value |
| the same in a context where only a type can appear (C++20, P0634) | `using value_type = C::value_type;`, a namespace-scope return type, a trailing return type, a class member declaration, a lambda parameter | the keyword became optional there; GCC 9, Clang 16, MSVC 19.28 (Visual Studio 2019 16.9, which accepts the return-type and alias forms that 16.8 rejects; cppreference lists 19.29) |
| a member template of a dependent object | `c.template get<0>()`, `T::template rebind<U>` | without it `<` is parsed as less-than |
| a member inherited from a dependent base class | `this->count`, or `Base<T>::count` | unqualified lookup does not look into a base that depends on a template parameter |

```cpp
// C++20
#include <cstddef>
#include <utility>

template <class T>
struct Slots {
    using value_type = T;
    T items[4]{};
    template <std::size_t I>
    constexpr const T& get() const { return items[I]; }

protected:
    std::size_t used = 0;
};

template <class T>
struct CountedSlots : Slots<T> {
    // Slots<T> is a dependent base: a bare `used` would not be found here.
    constexpr void push(T value) { this->items[this->used++] = std::move(value); }
    constexpr std::size_t size() const { return this->used; }
};

// C++20: no typename needed in a return type or an alias declaration.
template <class Container>
constexpr Container::value_type first_of(const Container& c) {
    return c.template get<0>();  // get is a member template of a dependent type
}

template <class Container>
using value_of = Container::value_type;

constexpr int check() {
    CountedSlots<int> slots;
    slots.push(5);
    slots.push(9);
    value_of<CountedSlots<int>> first = first_of(slots);
    return first + static_cast<int>(slots.size());
}

static_assert(check() == 7);

int main() { return check() == 7 ? 0 : 1; }
```

## 2. Argument-dependent lookup

For an unqualified call `f(args)`, ADL adds the namespaces and classes **associated** with each
argument type: for a class, its own namespace, the classes it derives from and their namespaces, and
for a class template specialisation also the namespaces of its **template arguments**. ADL finds
functions and function templates only; a variable or a function object with the same name in an
associated namespace is ignored. ADL is suppressed when ordinary lookup finds a class member, a
block-scope function declaration or anything that is not a function (such as a function object),
and when the name is qualified or parenthesised (`(f)(args)`).

Consequences:

- `std::vector<app::Order>` pulls `app` into the lookup of every unqualified call that takes the
  vector, and `app::Order` pulls in `std` if it derives from or is templated on something in `std`.
  An unqualified `find(v.begin(), v.end(), x)` may find `std::find` through the iterator type, or not,
  depending on whether the library's iterator is a class or a raw pointer. Qualify calls to
  algorithms (`std::ranges::find`) and leave unqualified calls for the customisation points you
  intend.
- A **hidden friend** (a `friend` function defined inside the class) is found only by ADL, never by
  ordinary lookup. It does not join the overload set of unrelated calls, which keeps overload
  resolution small and stops implicit conversions to the class from selecting it. Define operators
  and customisation overloads for a class this way.

## 3. Customisation points

A generic component needs a way for a user's type to supply behaviour (hash it, serialise it, swap it,
print it). The mechanisms, oldest first:

| Mechanism | How the user customises | Pitfalls | Status |
|---|---|---|---|
| class template specialisation (a trait) | `template <> struct Hash<app::Order> { ... };` in the trait's namespace | must be declared before the first use that would instantiate the primary; only allowed in `std` for a program-defined type and where the standard permits | fine; `std::hash`, `std::formatter` work this way |
| function template specialisation | `template <> void encode<app::Order>(...)` | specialisations do not take part in overload resolution, overloads do: the specialisation is silently skipped when another overload wins (`references/pitfalls.md`, section 3); specialising a standard function template is undefined behaviour since C++20 | avoid |
| ADL overload + the two-step | user writes `swap(Order&, Order&)` in `app`; the library writes `using std::swap; swap(a, b);` | every call site must remember the `using`; a qualified `std::swap(a, b)` skips the user's overload | still how `swap` and `begin`/`end` are found by older code |
| customisation point object (CPO), C++20 | user provides a member or an ADL overload; the library exposes a function object that tries them in a fixed order | the object must not be found by ADL itself and its own namespace must not offer a fallback by accident (the "poison pill" below) | `std::ranges::swap`, `std::ranges::begin`; the `std::ranges` algorithms are function objects too (P3136R1, a defect report against C++20) |
| `tag_invoke` (P1895) | user writes `friend auto tag_invoke(encode_t, const Order&, Sink&)` | one overload set for every customisation; heavy for compile time and diagnostics | **not standardised**; proposed for `std::execution` but replaced there by member functions |
| member functions | user writes `order.encode(sink)` | the type must be changed, which is impossible for a type the user does not own | the C++26 draft's `std::execution` customises this way (P2855R1): `set_value(rcvr, vs...)` is specified as `rcvr.set_value(vs...)` |

Guidance: for new code, offer a CPO that first tries a member function and then an ADL overload. The
member function is the easy case for types the user owns; the ADL overload (as a hidden friend, or in
the type's namespace) covers types the user cannot change. Do not build new infrastructure on
`tag_invoke`, and check which mechanism a library you depend on uses before customising it.

```cpp
// C++20
#include <concepts>
#include <cstdint>
#include <vector>

namespace wire {

struct Sink {
    std::vector<std::uint64_t> words;
    void put(std::uint64_t word) { words.push_back(word); }
};

namespace detail {

// Poison pill: unqualified lookup of `encode` inside this namespace finds this deleted template and
// stops, so only ADL can supply a user's overload. Without it a fallback declared here could match.
template <class T>
void encode(const T&, Sink&) = delete;

template <class T>
concept member_encodable = requires(const T& value, Sink& sink) { value.encode(sink); };

template <class T>
concept adl_encodable = requires(const T& value, Sink& sink) { encode(value, sink); };

struct encode_fn {
    template <class T>
        requires member_encodable<T> || adl_encodable<T> || std::integral<T>
    constexpr void operator()(const T& value, Sink& sink) const {
        if constexpr (member_encodable<T>) {
            value.encode(sink);
        } else if constexpr (adl_encodable<T>) {
            encode(value, sink);
        } else {
            sink.put(static_cast<std::uint64_t>(value));
        }
    }
};

}  // namespace detail

// The customisation point: a constant object, so ADL never finds it and it cannot be specialised.
inline constexpr detail::encode_fn encode{};

}  // namespace wire

namespace app {

struct Order {
    std::uint64_t id;
    std::int64_t price_ticks;

    // Hidden friend: found only by ADL, so it never joins unrelated overload sets.
    friend void encode(const Order& order, wire::Sink& sink) {
        sink.put(order.id);
        sink.put(static_cast<std::uint64_t>(order.price_ticks));
    }
};

struct Cancel {
    std::uint64_t order_id;
    void encode(wire::Sink& sink) const { sink.put(order_id); }  // member customisation
};

}  // namespace app

int main() {
    wire::Sink sink;
    wire::encode(app::Order{17, 1005}, sink);  // the ADL overload
    wire::encode(app::Cancel{17}, sink);       // the member function
    wire::encode(std::uint32_t{3}, sink);      // the built-in fallback for integers
    const std::vector<std::uint64_t> expected{17, 1005, 17, 3};
    return sink.words == expected ? 0 : 1;
}
```

What the object buys over a plain function template named `wire::encode`: a call written
`wire::encode(x, sink)` always goes through the one dispatch rule; a user cannot specialise it or
hijack it with a better-matching overload; it can be passed to algorithms as a value
(`std::ranges::for_each(orders, std::bind_back(wire::encode, std::ref(sink)))` in C++23); and the
constraint on `operator()` produces one readable diagnostic when a type supports none of the forms.
At run time it is the same as calling the selected function directly: the object has no state and
`operator()` is inline.

### Specialising in namespace `std`

Allowed: a specialisation of a standard **class** template when it depends on at least one
program-defined type and meets that template's requirements (`std::hash<app::Order>`,
`std::formatter<app::Order>`), unless the standard forbids it for that template (most
`<type_traits>` templates). Not allowed: adding declarations or overloads to `std`, and, since C++20,
specialising a standard **function** template; both are undefined behaviour. The baseline is in
`.claude/skills/advanced-cpp-engineering/references/templates-and-compile-time.md`.

## Sources

All retrieved 2026-11-30.

- https://en.cppreference.com/w/cpp/language/dependent_name (binding rules, `typename` optional
  contexts since C++20, `template` disambiguator), `language/adl`, `language/friend` (hidden friends),
  `language/unqualified_lookup`, https://en.cppreference.com/w/cpp/standard_library/cpo,
  https://en.cppreference.com/w/cpp/algorithm/ranges (algorithm function objects; P3136R1 as a
  defect report against C++20), `utility/ranges/swap`, `utility/functional/bind_front` (`bind_back`, C++23)
- https://eel.is/c++draft/temp.res, `temp.dep.candidate`, `basic.lookup.argdep`, `namespace.std`,
  `exec.recv` and `exec.set.value` (`set_value(rcvr, vs...)` is expression-equivalent to
  `rcvr.set_value(vs...)`; no `tag_invoke` in the draft)
- https://learn.microsoft.com/en-us/cpp/build/reference/zc-twophase?view=msvc-180 (two-phase lookup
  under `/permissive-` since Visual Studio 2017 15.3; the non-conforming default),
  https://learn.microsoft.com/en-us/cpp/cpp/attributes?view=msvc-180 (`/std:c++20` implies
  `/permissive-`)
- https://open-std.org/JTC1/SC22/WG21/docs/papers/2024/p2855r1.html (member customisation points for
  senders and receivers, replacing `tag_invoke`)
- Compiler Explorer, 2026-11-30: builds of every block above
