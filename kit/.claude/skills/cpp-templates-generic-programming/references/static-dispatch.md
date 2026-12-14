# Static dispatch: CRTP, deducing `this`, policies, tags, `std::variant`, expression templates

The techniques that let a generic design compile to the same instructions as hand-written code,
with the assembly that shows it, and the cost each one moves into compile time, code size or
maintainability. Checked on 2026-11-30 against cppreference (CRTP, explicit object parameters,
`[[no_unique_address]]`, iterator tags and concepts, `std::variant`, `std::visit`), the working draft
at eel.is (`variant.visit`), Microsoft Learn and Clang's attribute reference (`no_unique_address` on
MSVC targets), and the Eigen documentation on expression templates. Every block was compiled with
warnings as errors on GCC 16.2, Clang 23.1 (libstdc++ and libc++) and MSVC 19.51, run on GCC and
Clang, and run again under ASan and UBSan. Assembly is x86-64 at `-O2` (`/O2` for MSVC) from Compiler
Explorer on 2026-11-30, trimmed to the instructions that matter.

Why it matters on a hot path: a call through `virtual`, a function pointer or `std::function` is an
indirect branch that the optimiser usually cannot inline, so constant propagation, vectorisation and
dead-code removal stop at it. The techniques below keep the call direct. They are not free: each
distinct type or policy is another instantiation (compile time and code size, which can cost
instruction-cache misses on the hot path), everything lives in headers, and run-time substitution is
gone. Use them where a profile says the dispatch matters, and keep `virtual` at configuration-time
boundaries. The devirtualisation rules (`final`, speculative devirtualisation, whole-program
visibility) with their assembly are in
`.claude/skills/cpp-compilers-codegen/references/source-level-codegen.md`, section 5; the review
checklist for dispatch on a hot path is in
`.claude/skills/code-reviewer-cpp/references/hot-path-review.md` (part C4).

## 1. CRTP, and deducing `this` (C++23)

The **curiously recurring template pattern** gives a base class the derived type as a template
argument, so the base can call the derived class's functions directly. **Deducing `this`** (explicit
object parameter, C++23: GCC 14, Clang 18, MSVC 19.43 per the kit's C++23 reference) lets an ordinary
base class do the same from a member function template whose first parameter is the object.

```cpp
// C++23
#include <cstdint>

// CRTP. The private constructor plus `friend Derived` stops `struct B : CounterBase<A>`, a typo that
// would make the static_cast below undefined behaviour.
template <class Derived>
class CounterBase {
public:
    void on_event(std::uint32_t size) {
        auto& self = static_cast<Derived&>(*this);
        if (self.accept(size)) {
            ++accepted_;
            bytes_ += size;
        }
    }
    std::uint64_t accepted() const { return accepted_; }

private:
    CounterBase() = default;
    friend Derived;
    std::uint64_t accepted_ = 0;
    std::uint64_t bytes_ = 0;
};

struct SmallOnly : CounterBase<SmallOnly> {
    bool accept(std::uint32_t size) const { return size <= 512; }
};

// Deducing this: the base is not a template; Self is deduced from the object the call is made on.
struct Counter {
    template <class Self>
    void on_event(this Self& self, std::uint32_t size) {
        if (self.accept(size)) {
            ++self.accepted;
            self.bytes += size;
        }
    }
    std::uint64_t accepted = 0;
    std::uint64_t bytes = 0;
};

struct LargeOnly : Counter {
    bool accept(std::uint32_t size) const { return size > 512; }
};

void feed_crtp(SmallOnly& counter, std::uint32_t size) { counter.on_event(size); }
void feed_this(LargeOnly& counter, std::uint32_t size) { counter.on_event(size); }

int main() {
    SmallOnly small;
    LargeOnly large;
    feed_crtp(small, 100);
    feed_this(large, 1000);
    return (small.accepted() == 1 && large.accepted == 1) ? 0 : 1;
}
```

GCC 16.2, `-std=c++23 -O2`: both functions are the same five-instruction body, with no call:

```text
feed_crtp(SmallOnly&, unsigned int):         feed_this(LargeOnly&, unsigned int):
        cmp     esi, 512                             cmp     esi, 512
        ja      .L1                                  jbe     .L4
        ...     (add 1 and size to the two counters with one paddq)
.L1:    ret                                  .L4:    ret
```

Clang 23.1 produces the same shape. Differences that matter when choosing:

| | CRTP | deducing `this` |
|---|---|---|
| standard | C++98 | C++23 |
| base class | a template per derived type; no common base type | one ordinary class |
| wrong derived type | compiles; undefined behaviour unless guarded as above | impossible: `Self` is the real type |
| call through a base reference | `CounterBase<SmallOnly>&` still knows the derived type | `Counter&` deduces `Self = Counter`, and `self.accept` does not compile: the static type decides, there is no dynamic dispatch |
| restrictions | none | an explicit object member function cannot be `virtual` or `static`, and has no implicit `this` |

Use deducing `this` for mixins and for collapsing `const`/non-`const`/`&&` overload sets in C++23
code; keep CRTP where the code must build as C++20 or older, or where a base reference must still
carry the derived type.

## 2. Policy-based design

A **policy** is a template parameter that supplies one decision (what to do when full, how to lock,
whether to count). The class composes them, and a decision made at compile time leaves no branch at
run time. *Modern C++ Design* (2001) introduced the style with policies as base classes; the modern
form holds a policy as a member marked `[[no_unique_address]]` (C++20), so an empty policy takes no
space, and states each policy's requirements as a concept.

`[[no_unique_address]]` on MSVC: MSVC 19.51 accepts the standard attribute and ignores it (a
`static_assert` on the size fails, with no warning at `/W4`); the effective spelling there is
`[[msvc::no_unique_address]]`. Clang's attribute reference says the same for MSVC targets (clang-cl).

```cpp
// C++20
#include <array>
#include <concepts>
#include <cstddef>
#include <cstdint>
#include <optional>

#if defined(_MSC_VER)  // MSVC and clang-cl ignore the standard spelling
#define APP_NO_UNIQUE_ADDRESS [[msvc::no_unique_address]]
#else
#define APP_NO_UNIQUE_ADDRESS [[no_unique_address]]
#endif

template <class P>
concept FullPolicy = requires {
    { P::overwrite_oldest } -> std::convertible_to<bool>;
};

template <class P>
concept StatsPolicy = requires(P& p, const P& cp) {
    p.on_drop();
    { cp.drops() } -> std::convertible_to<std::uint64_t>;
};

struct RejectWhenFull {
    static constexpr bool overwrite_oldest = false;
};
struct OverwriteOldest {
    static constexpr bool overwrite_oldest = true;
};

struct NoStats {
    void on_drop() {}
    std::uint64_t drops() const { return 0; }
};
struct CountDrops {
    std::uint64_t count = 0;
    void on_drop() { ++count; }
    std::uint64_t drops() const { return count; }
};

template <class T, std::size_t N, FullPolicy Full = RejectWhenFull, StatsPolicy Stats = NoStats>
class Ring {
public:
    bool push(const T& value) {
        if (size_ == N) {
            stats_.on_drop();
            if constexpr (Full::overwrite_oldest) {
                head_ = (head_ + 1) % N;
                --size_;
            } else {
                return false;
            }
        }
        slots_[(head_ + size_) % N] = value;
        ++size_;
        return true;
    }

    std::optional<T> pop() {
        if (size_ == 0) {
            return std::nullopt;
        }
        const T value = slots_[head_];
        head_ = (head_ + 1) % N;
        --size_;
        return value;
    }

    std::uint64_t drops() const { return stats_.drops(); }

private:
    std::array<T, N> slots_{};
    std::size_t head_ = 0;
    std::size_t size_ = 0;
    APP_NO_UNIQUE_ADDRESS Stats stats_{};
};

// An empty policy costs no space; a stateful one costs its state.
static_assert(sizeof(Ring<std::uint64_t, 8>) == 8 * sizeof(std::uint64_t) + 2 * sizeof(std::size_t));
static_assert(sizeof(Ring<std::uint64_t, 8, RejectWhenFull, CountDrops>) ==
              sizeof(Ring<std::uint64_t, 8>) + sizeof(std::uint64_t));

int main() {
    Ring<int, 2, OverwriteOldest, CountDrops> ring;
    const bool first = ring.push(1);
    const bool second = ring.push(2);
    const bool third = ring.push(3);  // full: drops 1 and still reports success under OverwriteOldest
    const std::optional<int> oldest = ring.pop();
    return (first && second && third && oldest == 2 && ring.drops() == 1) ? 0 : 1;
}
```

Rules:

- Keep the number of policies and of their combinations small. Every combination is a distinct type
  with its own copy of every member function that is used.
- A policy is a compile-time decision. If the decision must change at run time (configuration, A/B),
  it is a value or a `virtual` boundary, not a policy.
- Constrain policy parameters with concepts. *Modern C++ Design* relied on documentation and on
  members of a class template being instantiated only when used ("optional functionality through
  incomplete instantiation"); a `requires` clause on the member says the same in code.

### What *Modern C++ Design* built that the standard now provides

The book (Andrei Alexandrescu, 2001) predates C++11. Its techniques are worth recognising in older
code; the replacements are standard now:

| Book technique | Replace with |
|---|---|
| compile-time assertion through an invalid type (`STATIC_CHECK`) | `static_assert` (C++11; message optional since C++17) |
| `Int2Type`, `Type2Type`, `Select`, convertibility test with `sizeof` | `std::integral_constant`, `std::type_identity` (C++20), `std::conditional_t`, `std::is_convertible_v`, `std::is_base_of_v`, concepts |
| typelists as nested pairs, with recursive algorithms | variadic templates, folds, `std::tuple`, pack indexing (C++26 draft) (`references/compile-time-programming.md`, section 3) |
| `TypeInfo` wrapper | `std::type_index` (C++11) |
| small-object allocator | `std::pmr::unsynchronized_pool_resource` and the other `std::pmr` resources (C++17); `.claude/skills/cpp-memory-allocators/SKILL.md` |
| generalised functors (`Functor`) | lambdas, `std::function`, `std::move_only_function` (C++23), `std::function_ref` (C++26 draft) (`references/type-erasure.md`) |
| `SingletonHolder` with creation and lifetime policies | a function-local `static` (initialisation is thread-safe since C++11), or `constinit` for constant initialisation; prefer passing the object explicitly |
| policy-based `SmartPtr` | `std::unique_ptr` with a deleter type (the deleter is a policy), `std::shared_ptr` |
| acyclic visitor, multimethods | `std::variant` with `std::visit` for a closed set of types (one or two variants) |

## 3. Tag dispatch, `if constexpr`, concepts

**Tag dispatch** selects an overload by passing an empty object whose type encodes a property. The
standard iterator tags form a hierarchy (`random_access_iterator_tag` derives from
`bidirectional_iterator_tag`, which derives from `forward_iterator_tag`, which derives from
`input_iterator_tag`), so an overload taking a base tag catches every stronger category. C++17's
`if constexpr` and C++20's concepts express the same choice more directly; all three produce the same
code.

```cpp
// C++20
#include <cstddef>
#include <iterator>
#include <list>
#include <type_traits>
#include <vector>

// C++98 style: dispatch on the iterator category tag.
template <class It>
void skip_impl(It& it, std::ptrdiff_t n, std::random_access_iterator_tag) {
    it += n;
}
template <class It>
void skip_impl(It& it, std::ptrdiff_t n, std::input_iterator_tag) {
    for (; n > 0; --n) {
        ++it;
    }
}
template <class It>
void skip_tag(It& it, std::ptrdiff_t n) {
    skip_impl(it, n, typename std::iterator_traits<It>::iterator_category{});
}

// C++17 style: one function, a compile-time branch.
template <class It>
void skip_if_constexpr(It& it, std::ptrdiff_t n) {
    using Category = typename std::iterator_traits<It>::iterator_category;
    if constexpr (std::is_base_of_v<std::random_access_iterator_tag, Category>) {
        it += n;
    } else {
        for (; n > 0; --n) {
            ++it;
        }
    }
}

// C++20 style: overloads ordered by concept subsumption.
template <std::input_iterator It>
void skip_concept(It& it, std::ptrdiff_t n) {
    for (; n > 0; --n) {
        ++it;
    }
}
template <std::random_access_iterator It>  // subsumes input_iterator: preferred when both match
void skip_concept(It& it, std::ptrdiff_t n) {
    it += n;
}

int main() {
    const std::vector<int> v{1, 2, 3, 4};
    const std::list<int> l{1, 2, 3, 4};
    auto vi = v.begin();
    auto li = l.begin();
    skip_tag(vi, 1);
    skip_if_constexpr(vi, 1);
    skip_concept(vi, 1);
    skip_tag(li, 1);
    skip_if_constexpr(li, 1);
    skip_concept(li, 1);
    return (*vi == 4 && *li == 4) ? 0 : 1;
}
```

The C++20 iterator concepts are not the same test as the C++98 tags: they check the operations and
`iterator_concept`, so an iterator whose `iterator_category` is weaker than its real capabilities (a
proxy iterator, `std::views::iota`'s iterator) can model `std::random_access_iterator` without having
`random_access_iterator_tag` as its category. Use the generation of test that the rest of the code
uses.

## 4. Static against dynamic polymorphism

| Mechanism | Dispatch | Inlining across the call | Open to new types at run time | Typical cost |
|---|---|---|---|---|
| template parameter, CRTP, deducing `this`, policy | none (direct call) | yes | no | instantiations, code size, headers |
| `std::variant` + `std::visit` / `switch` on `index()` | compare chain, jump table or table of function pointers, chosen by the library (section 5) | depends on the library and the number of alternatives | no (closed set) | recompiling users when an alternative is added |
| `virtual` on a `final` class through the final type | direct | yes | no | none beyond `virtual` itself |
| `virtual` through a base reference | indirect call, unless devirtualised | only when devirtualised | yes | indirect branch; no inlining |
| `std::function`, `std::move_only_function`, `std::function_ref`, function pointer | indirect call | no | yes | indirect branch; for owning wrappers a possible allocation (`references/type-erasure.md`) |

How to see the difference: read the hot function's assembly for `call` or `jmp` through a register or
memory operand; count `perf stat -e branches,branch-misses` and, when code size grew,
`L1-icache-load-misses` and `iTLB-load-misses`; and report p99.9 and p99.99 as well as the median,
because instruction-cache and branch-predictor misses show up in the tail first. Dispatching once per
batch instead of once per element removes most of the cost of a dynamic call without changing the
design (`hot-path-review.md`, part C4).

## 5. The cost model of `std::variant` and `std::visit`

The standard says (`variant.visit`): visiting **one** variant is constant time in the number of
alternatives, which in practice means a table or a switch, not a search; visiting several variants
at once has no complexity requirement. `std::visit` throws `std::bad_variant_access` when a variant is
**valueless by exception** (an exception escaped while it was changing alternative). How it is
implemented is the library's choice, and it differs:

```cpp
// C++17
#include <cstdint>
#include <variant>

struct Add {
    std::int64_t quantity;
};
struct Remove {
    std::int64_t quantity;
};
struct Reset {};
using Event = std::variant<Add, Remove, Reset>;

struct Apply {
    std::int64_t& level;
    void operator()(const Add& e) const { level += e.quantity; }
    void operator()(const Remove& e) const { level -= e.quantity; }
    void operator()(const Reset&) const { level = 0; }
};

std::int64_t apply_visit(const Event& event, std::int64_t level) {
    std::visit(Apply{level}, event);
    return level;
}

// The same decision written out: the compiler sees every case and chooses the branch structure.
std::int64_t apply_switch(const Event& event, std::int64_t level) {
    switch (event.index()) {
        case 0: return level + std::get_if<0>(&event)->quantity;
        case 1: return level - std::get_if<1>(&event)->quantity;
        case 2: return 0;
        default: return level;  // valueless_by_exception(): index() is std::variant_npos
    }
}

int main() {
    const Event events[] = {Add{5}, Remove{2}, Add{4}};
    std::int64_t a = 0;
    std::int64_t b = 0;
    for (const Event& e : events) {
        a = apply_visit(e, a);
        b = apply_switch(e, b);
    }
    return (a == 7 && b == 7 && apply_visit(Reset{}, a) == 0) ? 0 : 1;
}
```

What `apply_visit` compiled to (`-O2`, Compiler Explorer, 2026-11-30):

| Library | 3 alternatives (above) | 12 alternatives (same pattern) |
|---|---|---|
| libstdc++ (GCC 16.2; also Clang 23.1 with libstdc++) | two compares, handlers inlined; no valueless path for these trivially copyable alternatives | `call [_S_vtable + index*8]`: an indirect call through a table of function pointers, handlers not inlined |
| libc++ (Clang 23.1, `-stdlib=libc++`) | jump table: `jmp rax` through `.LJTI0_0`, handlers inlined, plus a valueless entry calling `__throw_bad_variant_access` | `call qword ptr [rdx + 8*rcx]` through a table, plus the valueless path |
| Microsoft STL (MSVC 19.51) | compare chain, handlers inlined, plus a valueless path that calls the throwing dispatcher | `jmp rax` through a jump table, plus the valueless path |

`apply_switch` compiled to a compare chain with the handlers inlined on all three. Conclusions:

- `std::visit` on a small variant is usually as cheap as a hand-written switch; on a larger variant,
  libstdc++ and libc++ moved to an indirect call through a table, which blocks inlining like a virtual
  call does. Where a variant with many alternatives is visited on the hot path, read the assembly; a
  `switch` on `index()` with `std::get_if` (or the fold in `references/compile-time-programming.md`,
  section 3) keeps every case visible to the optimiser.
- `std::variant` is a closed set: the alternatives are known where the variant is defined. That is
  what makes the dispatch cheap and why adding an alternative recompiles every user.
- A variant never allocates: its size is at least that of the largest alternative, plus the index,
  rounded up to the alignment (`std::variant<Add, Reset>` above is 16 bytes on the three libraries).
  One large, rare alternative makes every element large; hold that one by pointer.
- A variant whose alternatives can throw while being constructed can become valueless; then every
  `std::visit` keeps a throwing path. Alternatives with `noexcept` move constructors, or the pattern
  "construct the new value first, then assign", avoid it.
- Write the visitor as an overload set; C++17 needs the `overloaded` helper with a deduction guide,
  C++20 aggregate CTAD makes the guide unnecessary
  (`.claude/skills/cpp-standards/references/cpp17.md` has the helper).

## 6. Expression templates

An **expression template** makes `a * k + b` build a small object that describes the computation
instead of computing it; assigning that object to a destination runs one loop over all the
operations. It removes the temporaries and the extra passes over memory that plain operators create.

```cpp
// C++20
#include <array>
#include <cstddef>
#include <type_traits>
#include <utility>

// Opt-in: only types that declare themselves expressions get the operators below, so they never
// match unrelated types in the same namespace.
template <class T>
inline constexpr bool is_expr = false;

template <class T>
concept Expr = is_expr<std::remove_cvref_t<T>>;

// An lvalue operand (a named vector or node) is held by reference; an rvalue operand (a temporary
// node) is held by value, so no node refers to a temporary node.
template <class T>
using operand_t =
    std::conditional_t<std::is_lvalue_reference_v<T>, const std::remove_cvref_t<T>&, std::remove_cvref_t<T>>;

template <class L, class R>
struct Sum {
    L lhs;
    R rhs;
    double operator[](std::size_t i) const { return lhs[i] + rhs[i]; }
};

template <class E>
struct Scaled {
    E expr;
    double factor;
    double operator[](std::size_t i) const { return expr[i] * factor; }
};

template <class L, class R>
inline constexpr bool is_expr<Sum<L, R>> = true;
template <class E>
inline constexpr bool is_expr<Scaled<E>> = true;

template <Expr L, Expr R>
Sum<operand_t<L>, operand_t<R>> operator+(L&& lhs, R&& rhs) {
    return {std::forward<L>(lhs), std::forward<R>(rhs)};
}

template <Expr E>
Scaled<operand_t<E>> operator*(E&& expr, double factor) {
    return {std::forward<E>(expr), factor};
}

template <std::size_t N>
class Vec {
public:
    double operator[](std::size_t i) const { return data_[i]; }
    double& operator[](std::size_t i) { return data_[i]; }

    // The whole expression is evaluated here, in one loop. Safe when the destination also appears
    // in the expression only because every element i reads only element i of each operand.
    template <Expr E>
    Vec& operator=(const E& expr) {
        for (std::size_t i = 0; i < N; ++i) {
            data_[i] = expr[i];
        }
        return *this;
    }

private:
    std::array<double, N> data_{};
};

template <std::size_t N>
inline constexpr bool is_expr<Vec<N>> = true;

void axpy(Vec<1024>& out, const Vec<1024>& x, const Vec<1024>& y, double a) { out = x * a + y; }

int main() {
    Vec<4> x;
    Vec<4> y;
    Vec<4> out;
    for (std::size_t i = 0; i < 4; ++i) {
        x[i] = static_cast<double>(i);
        y[i] = 1.0;
    }
    out = x * 2.0 + y;
    const auto pending = x * 3.0 + y;  // a node tree that refers to x and y, not to temporaries
    out = pending;
    return (out[3] == 10.0) ? 0 : 1;
}
```

GCC 16.2 `-O2` compiles `axpy` to one vectorised loop over the 1024 elements (`movupd`, `mulpd`,
`addpd`, `movups`, two elements per iteration); Clang 23.1 to one vectorised loop handling eight
elements per iteration, behind a run-time overlap check that falls back to a scalar loop. The same computation written with operators that return a new `Vec` per step compiled
on GCC 16.2 to two loops, two `memset` calls to zero 8 KB temporaries, 16 KB of stack and an 8 KB
`memcpy` into the destination.

Pitfalls:

- **`auto` captures the expression, not the value.** `auto r = x * a + y;` is a node tree that refers
  to `x` and `y`; it is computed when read, every time it is read, and dangles if they go away. The
  design above at least never refers to a temporary node; a design that holds every operand by
  reference (as many simple versions do) dangles as soon as the statement ends. Eigen's
  documentation gives the same warning for `auto` with its expressions.
- **Aliasing.** Lazy evaluation is correct only when element `i` of the result depends on element `i`
  of each operand. A matrix product, a shift or a stencil read other elements; evaluated lazily into
  one of its own operands, it reads values it has already overwritten. Evaluate such operations into a
  temporary (Eigen does this for products by default).
- **Repeated work.** A node recomputes its value every time it is read. A lazily evaluated matrix
  product used inside another product, `(A * B) * C` with n-by-n matrices, recomputes each element of
  `A * B` once per use: about n⁴ multiply-adds instead of 2n³. Materialise expensive sub-results
  (Eigen evaluates nested products into temporaries).
- **Unconstrained operators** written as `template <class L, class R> auto operator+(const L&, const
  R&)` match every type in their namespace and every type that finds them by ADL. Constrain them, as
  above.
- **Compile time and diagnostics.** Every distinct expression shape is a new type; errors print the
  whole tree. Keep them for numeric kernels where the measured gain pays for it, or use a library that
  has done the work (Eigen, Blaze) rather than writing a new one.

## Sources

All retrieved 2026-11-30.

- https://en.cppreference.com/w/cpp/language/crtp, `language/member_functions` (explicit object
  parameter), `language/attributes/no_unique_address`, `iterator/iterator_tags`,
  `iterator/random_access_iterator`, `utility/variant`, `utility/variant/visit`,
  `utility/variant/valueless_by_exception`, `language/if`
- https://eel.is/c++draft/variant.visit (constant time for one variant; no requirement for several;
  `bad_variant_access` when valueless)
- https://clang.llvm.org/docs/AttributeReference.html (`no_unique_address`: ignored on MSVC targets,
  use `msvc::no_unique_address`); MSVC 19.51 behaviour observed with a `static_assert` on Compiler
  Explorer
- https://libeigen.gitlab.io/eigen/docs-nightly/TopicPitfalls.html and
  https://libeigen.gitlab.io/eigen/docs-nightly/TopicLazyEvaluation.html (the former
  eigen.tuxfamily.org pages: `auto` with expressions, repeated evaluation and dangling; products
  evaluated into temporaries because of aliasing; nested products evaluated into temporaries)
- `.claude/skills/cpp-standards/references/cpp23.md` (compiler versions for deducing `this`)
- Compiler Explorer, 2026-11-30: builds of every block; assembly of `feed_crtp`/`feed_this`,
  `apply_visit`/`apply_switch` with 3 and 12 alternatives on the three libraries, and `axpy` with
  and without expression templates
