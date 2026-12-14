# Pitfalls of generic code

The mistakes that templates make easy, each with the rule that avoids it and, where a program shows
it, a compiled example of the correct form (the broken form is described in comments, because it does
not compile or has undefined behaviour). Checked on 2026-11-30 against cppreference (definitions and
ODR, `inline`, explicit specialisation, overload resolution, `static_assert`, list initialisation,
reference initialisation and lifetime), the working draft at eel.is (`basic.def.odr`,
`temp.expl.spec`, `over.match.best`, `over.ics.rank`, `class.temporary`, `stmt.ranged`) and the GCC
16.2 manual. Every block was compiled with warnings as errors on GCC 16.2, Clang 23.1 (libstdc++ and
libc++) and MSVC 19.51, run on GCC and Clang, and run again under ASan and UBSan. The dangling
variants described in section 5 were built separately under ASan to confirm the reports quoted.

## 1. ODR and `inline`

A template, an `inline` function and an `inline` variable may be defined in every translation unit
that uses it, provided every definition is the same token sequence with the same meaning. An ordinary
function or variable must be defined once. The traps:

| Trap | Why it breaks | Fix |
|---|---|---|
| an explicit (full) specialisation of a function template defined in a header without `inline` | a full specialisation is not a template; it is an ordinary function, so two including translation units define it twice | mark it `inline`, or declare it in the header and define it in one source file |
| a namespace-scope variable or a static data member defined in a header | defined once per translation unit | `inline` (C++17); a `constexpr` static data member is implicitly `inline` since C++17 |
| a template or `inline` function in a header that calls a `static` function or uses an anonymous-namespace entity | each translation unit's definition refers to a different entity, so the definitions differ | give the helper external linkage (`inline`, or a `detail` namespace) |
| the same header compiled with different code-generation flags (`-march`, `-ffast-math`, `NDEBUG`, a feature macro) in different translation units | the "same" inline function or template instance has different bodies; the linker keeps one at random | one set of flags for everything that shares headers (`.claude/skills/cpp-compilers-codegen/SKILL.md`) |
| an explicit specialisation declared after a use that already instantiated the primary template | the program uses two different definitions for the same specialisation; no diagnostic is required | declare every specialisation next to the primary template or next to the type it is for |

Most ODR violations are "ill-formed, no diagnostic required": the build succeeds and the program
misbehaves. GCC reports some of them during link-time optimisation (`-Wodr`, on by default with
`-flto`); otherwise only review and consistent build flags prevent them.

```cpp
// C++17
#include <cstddef>
#include <cstdint>
#include <string_view>

// --- would be a header ---
template <class T>
std::string_view type_label(const T&) {
    return "value";
}

// A full specialisation is an ordinary function: without `inline`, two source files that include
// this header define it twice.
template <>
inline std::string_view type_label<std::uint64_t>(const std::uint64_t&) {
    return "u64";
}

// A variable template and an inline variable: one entity program-wide (C++17).
template <class T>
inline constexpr std::size_t wire_size = sizeof(T);

inline std::uint64_t messages_seen = 0;

struct Limits {
    static constexpr std::uint32_t max_depth = 16;  // implicitly inline since C++17
};
// --- end of header ---

int main() {
    ++messages_seen;
    const std::uint64_t id = 5;
    return (type_label(id) == "u64" && type_label(1.0) == "value" && wire_size<std::uint32_t> == 4 &&
            Limits::max_depth == 16 && messages_seen == 1)
               ? 0
               : 1;
}
```

## 2. Dependent names

The disambiguators `typename` and `template`, `this->` for members of a dependent base, and the C++20
contexts where `typename` became optional are in `references/lookup-and-customisation.md`, section 1.
The symptom to recognise: code that compiles with MSVC without `/permissive-` (or with
`/Zc:twoPhase-`) and fails with GCC and Clang, because that MSVC mode does not parse template bodies
until they are instantiated.

A related trap: `static_assert(false, "...")` in a template body or in a discarded `if constexpr`
branch was ill-formed (no diagnostic required) until CWG 2518 / P2593R1, a defect report applied back
to C++11, made it well-formed as long as the template is not instantiated with that branch. GCC
16.2, Clang 23.1 and MSVC 19.51 accept it in a discarded `if constexpr` branch even in C++17 mode
(tested); compilers that predate the defect report may not, and the portable spelling for them is a
dependent false value (`template <class> inline constexpr bool always_false = false;`).

## 3. Function template specialisation does not take part in overload resolution

Overload resolution chooses among **primary** function templates and non-template functions; only
after a primary template has won does the compiler look for an explicit specialisation **of that
template**. A specialisation of a template that loses is silently ignored, even when it is an exact
match.

```cpp
// C++17
#include <string_view>

// (1) a primary template
template <class T>
std::string_view describe(T) {
    return "generic";
}

// A specialisation of (1) for int*. It is not an overload.
template <>
std::string_view describe<int*>(int*) {
    return "specialisation of (1) for int*";
}

// (2) a second primary template, more specialised than (1) for pointers.
template <class T>
std::string_view describe(T*) {
    return "overload (2) for pointers";
}

// The fix: overload instead of specialising. A non-template function beats both templates on an
// exact match.
std::string_view describe_fixed(long*) { return "non-template for long*"; }
template <class T>
std::string_view describe_fixed(T*) {
    return "template for pointers";
}

int main() {
    int value = 0;
    long other = 0;
    // (1) and (2) compete; (2) is more specialised and wins, so (1)'s specialisation is never used.
    const bool surprise = describe(&value) == "overload (2) for pointers";
    const bool fixed = describe_fixed(&other) == "non-template for long*";
    return (surprise && fixed) ? 0 : 1;
}
```

Rules: never specialise a function template to customise behaviour; overload it, or forward to a class
template that can be specialised (including partially, which function templates cannot be), or offer
a customisation point object (`references/lookup-and-customisation.md`, section 3). Specialising a
standard library function template is undefined behaviour since C++20.

## 4. Overload resolution surprises

| Surprise | Why | Avoid it |
|---|---|---|
| a `T&&` overload is chosen over `const std::string&` for a non-const `std::string` lvalue, and for a string literal | `T&&` deduces an exact match (`std::string&`, `const char(&)[N]`); binding to the less cv-qualified reference ranks better | constrain the template (`requires (!std::convertible_to<T, std::string_view>)`), or take one parameter type and let conversions happen |
| a forwarding constructor is chosen to copy a non-const object | same rule | constrain it (`references/deduction-forwarding-variadics.md`, section 2) |
| `f<double>(x)` calls the template although a non-template `f(double)` exists | explicit template arguments make only templates candidates | do not pass explicit arguments to a function that is also overloaded with non-templates |
| a member function template of a base class is not found from the derived class | a member with the same name in the derived class hides every base member of that name, templates included | `using Base::name;` in the derived class |
| `T{a, b}` and `T(a, b)` construct different things in generic code | braces prefer an `std::initializer_list` constructor: `std::vector<int>{3, 0}` has two elements, `std::vector<int>(3, 0)` three | factories that forward arguments use parentheses, as `std::make_unique` and `emplace_back` do; aggregates accept parentheses since C++20 |
| an unconstrained operator template (`template <class L, class R> auto operator+(const L&, const R&)`) matches unrelated types found by ADL | it is an exact match for everything | constrain it to the library's own types (`references/static-dispatch.md`, section 6) |

```cpp
// C++20
#include <concepts>
#include <cstddef>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

struct Log {
    std::vector<std::string> lines;
    std::size_t text_calls = 0;
    std::size_t generic_calls = 0;

    void write(std::string_view text) {
        ++text_calls;
        lines.emplace_back(text);
    }

    // Without the constraint this template would take std::string lvalues and string literals,
    // since it matches them exactly.
    template <class T>
        requires(!std::convertible_to<const T&, std::string_view>)
    void write(const T& value) {
        ++generic_calls;
        lines.push_back(std::to_string(value));
    }
};

// Generic factory: parentheses, not braces, so a vector of (count, value) is built as intended.
template <class T, class... Args>
T make(Args&&... args) {
    return T(std::forward<Args>(args)...);
}

int main() {
    Log log;
    std::string name = "fill";
    log.write(name);    // string_view overload
    log.write("text");  // string_view overload
    log.write(42);      // template
    const auto three_zeros = make<std::vector<int>>(3, 0);
    const std::vector<int> two_elements{3, 0};
    return (log.text_calls == 2 && log.generic_calls == 1 && three_zeros.size() == 3 &&
            two_elements.size() == 2)
               ? 0
               : 1;
}
```

## 5. Dangling references in generic code

Forwarding passes references through, so a generic function can hand back a reference to an object
that dies at the end of the caller's statement. The compiler accepts all of these; AddressSanitizer
finds them at run time when the dead object's memory is reused or poisoned.

| Pattern | What dangles | Fix |
|---|---|---|
| `const auto& m = std::max(a, b + 1);` and any function returning one of its `const T&` parameters | the temporary `b + 1` dies at the end of the statement | take the result by value: `const auto m = std::max(a, b + 1);` |
| a function returning `decltype(auto)` or `auto&&` of something reached through a temporary argument | the temporary argument | return by value when an argument may be a temporary, or overload rvalue arguments to return by value |
| a class that stores `const T&` or `T&&` received from a constructor | the argument, if it was a temporary | store by value; or make the type a view and document it (and do not let it be returned) |
| a lambda capturing forwarded arguments by reference, stored or returned | the arguments | capture by value or move: C++20 `[...xs = std::forward<Args>(args)]` |
| `for (auto& x : get_holder().items())` | before C++23, the holder returned by `get_holder()` dies before the loop body runs | C++23 extends temporaries in the range initializer (GCC 15, Clang 20 per the kit's C++23 reference (cppreference lists 19), MSVC 19.51); in older modes bind the holder to a local first |
| an expression-template result stored with `auto` | the operands, or temporary nodes | `references/static-dispatch.md`, section 6 |
| using an argument after `std::forward` or `std::move` of it | it may have been moved from | forward each parameter once, last |

```cpp
// C++17
#include <algorithm>
#include <string>
#include <utility>
#include <vector>

// Returns by value: safe whatever the caller passes.
template <class T>
T larger_of(const T& a, const T& b) {
    return a < b ? b : a;
}

// Stores what it is given by value; a temporary argument is moved in, not referred to.
template <class T>
class Labelled {
public:
    template <class U>
    explicit Labelled(U&& label) : label_(std::forward<U>(label)) {}
    const T& label() const { return label_; }

private:
    T label_;
};

std::vector<int> load() { return {3, 1, 2}; }

int main() {
    const int base = 5;
    // const auto& m = std::max(base, base + 1);  // would dangle: refers to the temporary base + 1
    const int m = std::max(base, base + 1);        // a copy: safe
    const std::string longer = larger_of(std::string("bid"), std::string("offer"));
    const Labelled<std::string> label{std::string("venue")};

    // Bind the temporary container to a local before iterating over a part of it (needed before C++23).
    const std::vector<int> loaded = load();
    int total = 0;
    for (const int v : loaded) {
        total += v;
    }
    return (m == 6 && longer == "offer" && label.label() == "venue" && total == 6) ? 0 : 1;
}
```

The broken variant, `const auto& m = std::max(base, base + 1);` followed by a read of `m` with
`base` computed at run time, on Compiler Explorer, 2026-11-30:

- AddressSanitizer reported `stack-use-after-scope` with GCC 16.2 at `-O1` and with Clang 23.1 at
  `-O0`; Clang 23.1 at `-O1` optimised the read and reported nothing. Run sanitizer builds at `-O0`
  or `-O1` and do not take a clean run as proof.
- GCC 16.2 warned at compile time ("possibly dangling reference to a temporary",
  `-Wdangling-reference`, which the manual says `-Wextra` enables; `-Wall` alone did not show it).
  Clang 23.1 with `-Wall -Wextra` did not warn. The warning does not see through every wrapper; treat
  it as a help, not a guarantee.

## 6. Code bloat

Every distinct set of template arguments is another copy of the code. The causes and measurements are
in `references/compile-cost-and-diagnostics.md`, section 4, and the link-time remedies (`extern
template`, identical-code folding) in
`.claude/skills/cpp-compilers-codegen/references/templates-modules-cross.md`, section 1. The pitfall to
recognise in review: a template parameter added "for flexibility" that every caller sets to a
different type, on code that runs on the hot path.

## Sources

All retrieved 2026-11-30.

- https://en.cppreference.com/w/cpp/language/definition (ODR), `language/inline`,
  `language/template_specialization` (a full specialisation is not a template; declare before first
  use), `language/function_template` (specialisations do not participate in overload resolution),
  `language/overload_resolution`, `language/static_assert` (CWG 2518 / P2593R1 as a defect report
  against C++11), `language/list_initialization`, `language/reference_initialization` (lifetime of
  temporaries), `language/range-for` (C++23 temporary lifetime extension), `algorithm/max` (dangling
  reference note), `language/aggregate_initialization` (parenthesised aggregate initialisation, C++20)
- https://eel.is/c++draft/basic.def.odr, `temp.expl.spec`, `over.match.best`, `over.ics.rank`,
  `class.temporary`, `stmt.ranged`
- https://gcc.gnu.org/onlinedocs/gcc/Warning-Options.html (`-Wno-odr`: ODR violations during
  link-time optimisation, enabled by default), https://gcc.gnu.org/onlinedocs/gcc/C_002b_002b-Dialect-Options.html
  (`-Wdangling-reference`, enabled by `-Wextra`, with `std::max` as the manual's own example)
- `.claude/skills/cpp-standards/references/cpp23.md` (range-`for` lifetime extension support)
- Compiler Explorer, 2026-11-30: builds of every block and the ASan runs of the dangling variants
