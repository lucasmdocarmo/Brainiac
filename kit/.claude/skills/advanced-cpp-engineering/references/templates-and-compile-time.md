# Templates, Name Resolution, and Compile-Time Programming

Templates are a second execution environment inside the compiler. This file covers how names are
found, how overloads are chosen, how to constrain a template, what compile-time evaluation can and
cannot do, and what each of those costs in build time.

## Name lookup: the part that produces the unreadable errors

- **Two-phase lookup.** Non-dependent names are bound when the template is *defined*; dependent
  names when it is *instantiated*. A name that depends on a template parameter and is a type needs
  `typename`; a member template needs `template`:

```cpp
template <class C> auto f(C& c) {
  typename C::value_type v{};        // typename: C::value_type is a dependent type
  v = c.template get<0>();           // template: get is a dependent member template
  return v;
}
```

  (C++20, P0634, made `typename` optional where only a type is possible, which removed most but not
  all of these; implemented in GCC 9, Clang 16 and MSVC 19.29. It is still required in the block
  scope above.)

- **ADL (argument-dependent lookup)** adds the namespaces of the argument types to unqualified
  lookup. This is why `swap(a, b)` with a preceding `using std::swap;` picks a user's `swap` and
  falls back to the standard one - the two-step idiom. It is also why an unqualified call in a
  template can silently bind to something the author never saw.
- **CPOs and niebloids** (C++20) exist to stop that. `std::ranges::find` behaves as a function
  *object*, not a function template: it is not found by ADL, it switches ADL off when found by
  unqualified lookup, and it cannot be given explicit template arguments or be specialized. The
  design lesson generalizes: when you need a customization point, a constrained function object
  beats an overload set you invite users to add to. (`tag_invoke` was the pre-standard idiom for
  this; `std::execution` in the C++26 draft does not use it and customizes through member
  functions such as `sndr.connect(rcvr)` - do not build new infrastructure on it without checking
  what the target standard settled on.)
- A class template in `namespace std` may be specialized only when the specialization depends on
  at least one program-defined type and the standard does not forbid it for that template
  (`std::hash` and `std::formatter` are the usual cases; the `<type_traits>` templates other than
  `std::common_type` and `std::basic_common_reference` are forbidden). Since C++20 specializing a
  standard function template is UB. Adding any other declaration to `std`, overloads included, is
  UB.

## Overload resolution, in the order the compiler applies it

1. Build the candidate set (ordinary lookup + ADL + template argument deduction).
2. Drop candidates whose constraints are not satisfied, or whose deduction failed - **SFINAE**
   applies only to errors in the immediate context of the signature; an error in the body is a hard
   error.
3. Rank by implicit conversion sequence: exact match > promotion > standard conversion >
   user-defined conversion > ellipsis.
4. Non-template beats template on an otherwise equal match; more specialized template beats less
   specialized; more constrained beats less constrained (subsumption).

Practical consequences: a `T&&` forwarding constructor is a better match than the copy constructor
for a non-const lvalue, which is the classic "my perfect-forwarding constructor hijacks copies"
bug - constrain it. Implicit conversions are where surprise candidates come from; `explicit` on
single-argument constructors and conversion operators removes them.

## Constraining: concepts over SFINAE

```cpp
// C++20
#include <ranges>
#include <type_traits>

template <class T>
concept Arithmetic = std::is_arithmetic_v<T>;

template <std::ranges::contiguous_range R>
  requires Arithmetic<std::ranges::range_value_t<R>>
auto sum(R&& r);
```

- Prefer a named concept to an anonymous `requires` clause: it appears in the diagnostic.
- `requires requires { ... }` is a requires-clause containing a requires-expression - correct but
  usually a sign the constraint deserves a name.
- Subsumption only works across concepts built from the same atomic constraints, and two atomic
  constraints are the same only when they come from the same expression in the source. Two
  `requires`-expressions written out twice never subsume each other, even with identical text,
  which is why "more constrained" sometimes fails to disambiguate (the call is ambiguous on
  GCC 16.2, Clang 23.1 and MSVC 19.51; naming the concepts fixes it).
- Legacy equivalents to recognize in older code: `std::enable_if_t` in a defaulted template
  parameter, `std::void_t` detection idiom, tag dispatch. Replace with concepts when the project's
  standard allows; do not rewrite working SFINAE purely for fashion.

## Compile-time evaluation

| Spelling | Meaning |
|---|---|
| `constexpr` function (C++11) | *May* be evaluated at compile time. Called at runtime with runtime arguments. |
| `consteval` function (C++20) | **Must** be - an immediate function; every call must produce a constant expression. |
| `constexpr` variable (C++11) | Constant-initialized, implies `const`, literal type. |
| `constinit` variable (C++20) | Constant-initialized, **not** const; says nothing about destruction. |
| `if consteval` (C++23) | Branch on whether we are in a constant evaluation. |
| `std::is_constant_evaluated()` (C++20) | Same question as a function - and `if constexpr (std::is_constant_evaluated())` is **always true**, a bug; use plain `if`, or `if consteval`. GCC 16.2, Clang 23.1 and MSVC 19.51 all warn about it. |

What C++20 unlocked inside constant evaluation: `new`/`delete` (transient only - anything allocated
during constant evaluation must be freed before it ends, so `constexpr std::vector` works as a
local but cannot escape to runtime), virtual calls, `try`/`catch` blocks (no throwing; the C++26
draft allows an exception that is thrown and caught within the evaluation), and `constexpr`
destructors, which is what made `std::string` and `std::vector` constexpr-usable.

Use it for: lookup tables, unit/dimension checks, parsing a configuration DSL into a validated
structure, `static_assert`-ing invariants. The trade is build time - spend it on invariants, not on
proving you can compute Fibonacci in the compiler.

## Compile-time cost model (build time is a design force)

- Every distinct set of template arguments is a separate instantiation, and every translation
  unit that uses it instantiates it again; the linker keeps one copy of each and discards the
  rest. So the cost grows with the number of distinct instantiations, their size, and the number
  of translation units that repeat them. The standard does not say how long any of it takes:
  measure (last item).
- **An alias template is not itself a class to instantiate**; `typename X<T>::type` instantiates
  `X<T>`. The standard `_t` aliases are specified as `X<T>::type`, so what they cost depends on how
  the library implements `X`; prefer them to hand-written trait classes and measure.
- Prefer a fold expression (C++17) or a pack expansion to recursive instantiation: recursion needs
  one instantiation per element, a fold needs one for the whole pack.
- `std::make_index_sequence` is built on a compiler intrinsic (`__make_integer_seq` in Clang,
  `__integer_pack` in GCC) - use it rather than rolling your own.
- `extern template` (explicit instantiation declaration, C++11) in headers plus one explicit
  instantiation definition in a TU stops the other translation units from implicitly
  instantiating the same template. It has no such effect on inline member functions: those are
  still instantiated where they are used, so that they can be inlined ([temp.inst]).
- Type erasure instantiates the implementation once and reaches it through an indirect call; a
  policy or CRTP parameter instantiates it once per type and lets the compiler inline it. The
  first costs run time, the second build time and code size - see `design-patterns.md`.
- Measure, don't guess: Clang's `-ftime-trace` (Clang 9 or later) writes a Chrome-trace JSON file
  per translation unit; ClangBuildAnalyzer, a third-party tool, aggregates those files and lists
  the templates that took longest to instantiate and the most expensive headers. GCC's
  `-ftime-report` prints the time consumed by each pass.

## CRTP, and what replaces it

```cpp
template <class Derived>
struct Comparable {                                   // static polymorphism, no vtable
  bool operator<(const Derived& o) const {
    return static_cast<const Derived&>(*this).key() < o.key();
  }
};
struct Row : Comparable<Row> { int key() const; };
```

CRTP gives compile-time dispatch, inlining, and no per-object cost; it costs a template parameter
that infects every signature and makes the hierarchy non-homogeneous (no `vector<Base*>`). In C++23
**deducing this** replaces the mixin form of CRTP with a plain base class, and makes recursive
lambdas expressible. Use CRTP for static interface injection; use virtual when runtime substitution
is an actual requirement; use type erasure at a stable boundary where neither fits.

## C++26 items to recognize (verify toolchain support before relying on any)

C++26 is a draft, not a published standard. Support below is as of 2026-11-26, from
`.claude/skills/cpp-standards/references/cpp26.md`.

- **Reflection**: the `^^` reflection operator produces a `std::meta::info`; splicers `[: :]` turn
  one back into code. It can replace much macro and TMP-based code generation - enum-to-string,
  struct field enumeration, serialization. GCC 16 only, and only with `-freflection`.
- **`template for`** - expansion statements, iterating a pack or a reflection range at compile time
  without recursion. GCC 16; Clang 23 partial.
- **Pack indexing** - `pack...[N]`, removing the `std::tuple_element` dance. GCC 15, Clang 19.
- **Contracts** - `pre`/`post`/`contract_assert` (see `exception-safety.md`). GCC 16.
- **`std::execution`** (senders/receivers) - the standard's structured-concurrency model. No
  standard library ships it yet, so today it is a direction to design toward, not something to
  build on.

MSVC 19.51 implements none of these.

## Review questions

- Does any unqualified call in a template rely on ADL finding the right overload, and is that
  intentional?
- Is any forwarding constructor unconstrained, so it out-competes the copy constructor?
- Is any `if constexpr (std::is_constant_evaluated())` present? It is always true.
- Are heavy templates explicitly instantiated once, or re-instantiated in every TU?
- Is CRTP being used where plain virtual dispatch would be measurably fine and much simpler?
