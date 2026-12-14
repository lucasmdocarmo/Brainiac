# Values, interfaces and dependency inversion

The two decisions that shape every C++ component: which types are values and which have identity,
and how a high-level policy depends on a low-level detail without paying a virtual call it does not
need. Template mechanics (constraints, CRTP, deducing `this`, type erasure internals) are in
`.claude/skills/cpp-templates-generic-programming/SKILL.md`; this file is about choosing.

## Contents

1. Value semantics first
2. Strong types cost nothing
3. Ports: four ways to depend on an abstraction
4. `final` and devirtualisation, measured
5. Composition root and test seams
6. Review questions
7. Sources

## 1. Value semantics first

A value type is one where a copy is an independent object, equality compares state, and nothing
outside the object can change it behind your back. Prefer them for everything that is data
(prices, orders, configuration, messages, snapshots) because:

- **Reasoning stays local.** A function that takes a value cannot be surprised by an alias; a
  function that returns a value has no lifetime question for the caller.
- **Threads stay apart.** Handing a copy to another thread shares nothing, so it needs no lock
  (Core Guidelines CP.3, cited in `.claude/rules/cpp/performance.md`).
- **Containers stay contiguous.** `std::vector<Order>` keeps the orders side by side;
  `std::vector<std::unique_ptr<Order>>` adds a pointer load per element and puts each order wherever
  the allocator placed it. Section 4 of `clean-code-vs-performance.md` shows what that does to the
  generated code.
- **The rule of zero applies.** Members that manage themselves give correct copy, move and
  destruction with nothing written (C.20 in `.claude/rules/cpp/coding-style.md`).

Use a type with identity instead (no copy, often no move) for things that *are* one thing: a
session, a socket, a thread, a hardware queue. Make that explicit: delete the copy operations, and
for a polymorphic base keep them non-public (C.67, "A polymorphic class should suppress public
copy/move").

What value semantics costs, and how to keep it cheap:

| Cost | When | Remedy |
|---|---|---|
| a deep copy (allocation plus O(n)) | a large value passed or returned by copy where the old one was still needed | pass by `const&`; move when the caller is done with it; see section 1 of `functional-techniques.md` for the measured case |
| moving instead of sharing | a big snapshot read by many components | share immutable data through `std::shared_ptr<const T>` built once, off the hot path, or a reference whose lifetime is documented |
| slicing | a derived object copied into a base | polymorphic bases do not copy (C.67) |

## 2. Strong types cost nothing

Wrapping an `int64_t` in a struct makes a price, a quantity and a notional different types. The
compiler then rejects swapped arguments and meaningless arithmetic, and the generated code is the
same as for the raw integer.

```cpp
// C++20
#include <cassert>
#include <compare>
#include <cstdint>
#include <type_traits>

// Strong types: the compiler rejects a quantity where a price is expected, at no run-time cost.
struct Ticks {   // price in integer ticks
    std::int64_t v;
    friend constexpr auto operator<=>(Ticks, Ticks) = default;
};
struct Qty {
    std::int64_t v;
    friend constexpr auto operator<=>(Qty, Qty) = default;
};
struct Notional {
    std::int64_t v;
    friend constexpr auto operator<=>(Notional, Notional) = default;
};

// Only the operations that make sense exist.
constexpr Notional operator*(Ticks p, Qty q) { return Notional{p.v * q.v}; }
constexpr Qty operator+(Qty a, Qty b) { return Qty{a.v + b.v}; }

static_assert(sizeof(Ticks) == sizeof(std::int64_t) && std::is_trivially_copyable_v<Ticks>);
static_assert(std::is_aggregate_v<Qty>);

constexpr Notional order_value(Ticks price, Qty qty) { return price * qty; }
// order_value(Qty{10}, Ticks{5});   // does not compile: arguments swapped
// Ticks{5} + Ticks{6};              // does not compile: adding prices has no meaning here

int main() {
    static_assert(order_value(Ticks{1'000}, Qty{3}) == Notional{3'000});
    const Qty total = Qty{2} + Qty{5};
    assert(total == Qty{7} && total > Qty{6});
}
```

The evidence for "nothing": `Notional typed(Ticks p, Qty q) { return Notional{p.v * q.v}; }` and
`std::int64_t raw(std::int64_t p, std::int64_t q) { return p * q; }` compile to the same three
instructions (`mov`, `imul`, `ret`) on GCC 16.2 at `-O2` and on MSVC 19.51 at `/O2`. That holds
because the wrapper is trivially copyable and fits a register, so the calling conventions pass it
like the integer (`.claude/skills/cpp-computer-architecture/references/abi-and-calling-conventions.md`).
Keep the `static_assert`s: a wrapper that gains a user-written destructor or copy constructor stops
being trivially copyable and is then passed in memory.

Defaulted `operator<=>` (C++20) also gives `==`; below C++20, write `==` and `<` by hand.

## 3. Ports: four ways to depend on an abstraction

Dependency inversion says the high-level policy owns the interface and the low-level detail
implements it (the dependency rule in
`.claude/skills/advanced-cpp-engineering/references/architecture-patterns.md`). In C++ the
interface does not have to be a virtual class. Pick the mechanism per seam:

| Port | When it fits | Cost per call | Cost elsewhere |
|---|---|---|---|
| **concept-constrained template parameter** | the implementation is chosen at build time; the caller is on a hot path | none beyond the callee: a direct call the compiler can inline | the user is a template (in a header, one instantiation per implementation); compile time |
| **abstract class** (I.25, C.121) | chosen at run time, loaded from a plugin, or must change without recompiling the caller | an indirect call that blocks inlining, unless devirtualised (section 4) | an allocation per object if owned through `std::unique_ptr`; a vtable pointer per object |
| **type-erased value** (`std::function`, `std::move_only_function`, a hand-written erasure) | a stored callback or strategy whose concrete type the owner must not know | an indirect call | may allocate when assigned; the in-place limits per library are in `.claude/skills/cpp-templates-generic-programming/references/type-erasure.md` |
| **function reference** (`std::function_ref`, C++26 draft, or a C++17 hand-written one) | a callback used only during the call | an indirect call | none: it owns nothing and must not outlive the callable |

The domain logic can be written once against the compile-time port and still accept a run-time
implementation through a one-line bridge, so the choice stays local to the composition root:

```cpp
// C++20
#include <array>
#include <cassert>
#include <concepts>
#include <cstdint>

// The domain owns the port. Two spellings of the same port:

// 1. Compile-time port: any type with this member works; calls are direct and inlinable.
template <class T>
concept PositionSource = requires(const T& t, std::uint32_t instrument) {
    { t.position(instrument) } -> std::same_as<std::int64_t>;
};

// 2. Run-time port: an abstract class, for when the implementation is chosen at run time
//    or must be replaced without recompiling the caller.
class PositionPort {
public:
    virtual ~PositionPort() = default;
    virtual std::int64_t position(std::uint32_t instrument) const = 0;

protected:
    PositionPort() = default;
    PositionPort(const PositionPort&) = default;
    PositionPort& operator=(const PositionPort&) = default;
};

// The domain logic is written once, against the compile-time port.
template <PositionSource Positions>
class LimitCheck {
public:
    LimitCheck(const Positions& p, std::int64_t limit) : positions_(&p), limit_(limit) {}
    [[nodiscard]] bool allows(std::uint32_t instrument, std::int64_t signed_qty) const {
        const std::int64_t after = positions_->position(instrument) + signed_qty;
        return after <= limit_ && after >= -limit_;
    }

private:
    const Positions* positions_;  // borrowed, never null; a pointer keeps LimitCheck assignable (C.12)
    std::int64_t limit_;
};

// Production adapter: flat array owned by the trading thread. `final`: where the static type is
// BookPositions, the compiler may call position() directly (section 4).
class BookPositions final : public PositionPort {
public:
    std::int64_t position(std::uint32_t i) const override { return pos_[i]; }
    void apply(std::uint32_t i, std::int64_t q) { pos_[i] += q; }

private:
    std::array<std::int64_t, 1024> pos_{};
};

// Bridge: run-time port seen through the compile-time one (one indirect call per use).
struct ViaPort {
    const PositionPort* port;
    std::int64_t position(std::uint32_t i) const { return port->position(i); }
};

// Test fake: no inheritance needed for the compile-time port.
struct FixedPositions {
    std::int64_t value;
    std::int64_t position(std::uint32_t) const { return value; }
};

int main() {
    // Composition root: the concrete types are chosen here and nowhere else.
    BookPositions book;
    book.apply(7, 90);
    const LimitCheck hot{book, 100};  // direct calls
    assert(hot.allows(7, 10) && !hot.allows(7, 11));

    const ViaPort via{&book};
    const LimitCheck plugin{via, 100};  // indirect calls, implementation swappable at run time
    assert(plugin.allows(7, -190) && !plugin.allows(7, -191));

    const FixedPositions fake{-100};
    const LimitCheck in_test{fake, 100};
    assert(in_test.allows(1, 200) && !in_test.allows(1, -1));
}
```

`LimitCheck` stores a pointer to its port, so the port must outlive it; that is a lifetime
contract of the composition root, and a reason to build the object graph in one place.

Guidelines for the choice:

- **An interface with one production implementation and no run-time substitution is not a virtual
  class.** Make it a concept, or a concrete class; the baseline's over-engineering detector says the
  same (`.claude/skills/advanced-cpp-engineering/references/design-patterns.md`).
- **"For tests" is not a reason for `virtual` on a hot path.** A concept accepts a fake; a mocking
  framework that needs virtual functions (GoogleMock) can mock the run-time port used only in tests,
  or a template parameter (`.claude/skills/cpp-testing/references/googletest.md`).
- **Keep run-time ports coarse.** One virtual call per message or per batch costs little; one per
  field read or per element does not. Move the loop to the far side of the port
  (`process(std::span<const Order>)`, not `process(const Order&)` a million times).
- **Do not make a function virtual without a reason** (C.132), and prefer interfaces without data
  (I.25, "Prefer empty abstract classes as interfaces to class hierarchies").

## 4. `final` and devirtualisation, measured

`final` on a class lets the compiler call a virtual function directly when it knows the object's
static type is that class: no further override can exist. It does not help a call made through a
base reference. Compiled at `-O2` (`/O2` for MSVC), with `BookPositions` `final` and an otherwise
identical `OpenPositions` not:

| Call | GCC 16.2 | Clang 23.1 | MSVC 19.51 |
|---|---|---|---|
| `b.position(i)`, `b` is `const BookPositions&` (final) | inlined body, no call | inlined body, no call | inlined body, no call |
| `b.position(i)`, `b` is `const OpenPositions&` | speculative: compares the vtable slot with `OpenPositions::position`, inlines on match, otherwise `jmp` through the register | `jmp` through the vtable | `jmp` through the vtable |
| `p.position(i)`, `p` is `const PositionPort&` | speculative compare against both classes it saw in the translation unit, indirect fallback | `jmp` through the vtable | `jmp` through the vtable |

What follows for design:

- Mark leaf implementation classes `final`, and let the hot caller hold the concrete type (a
  template parameter, or a member of the concrete type). The Core Guidelines advise using `final`
  on classes sparingly (C.139) because it forbids extension; a leaf adapter in an application has
  no extension to forbid.
- GCC's speculative devirtualisation depends on which classes are visible to the optimiser (and
  grows with LTO); it is not something to design for. Read the assembly of the hot function
  (`.claude/skills/cpp-compilers-codegen/references/reading-compiler-output.md`).
- Whole-program devirtualisation (`-fwhole-program-vtables` with LTO on Clang, GCC's LTO) is a build
  decision covered in `.claude/skills/cpp-compilers-codegen/references/source-level-codegen.md`.

## 5. Composition root and test seams

Construct the object graph in one place (usually `main` or a `build_system()` function called by
it), pass dependencies through constructors, and let nothing reach for a global. The baseline
explains why no DI container is needed
(`.claude/skills/advanced-cpp-engineering/references/design-patterns.md`, "Dependency injection
without a framework"). Two C++ specifics:

- **The composition root is also the lifetime root.** Objects that hold pointers or references to their
  dependencies (like `LimitCheck` above) must be built after and destroyed before those
  dependencies; declaring them in that order in one scope gives exactly that, because destruction
  runs in reverse order of construction.
- **Singletons are the opposite of a composition root** (I.3, "Avoid singletons"). When one exists
  already, the incremental fix is a parameter with a default that reads the singleton, then moving
  the default outward (`refactoring-legacy.md`, section 2).

## 6. Review questions

- Is this type data or an identity? If data, is it a value with the rule of zero? If identity, are
  copies deleted and, for a polymorphic base, copy and move non-public?
- Could two parameters of the same primitive type be swapped by a caller? Would a strong type stop
  it, and does a `static_assert` keep the wrapper trivially copyable?
- Does every virtual interface have a run-time reason (more than one implementation chosen at run
  time, a plugin, a binary boundary)? If not, why is it not a concept or a concrete class?
- On the hot path, does the caller hold the concrete (`final`) type, and does the assembly show a
  direct call?
- Is the object graph built in one place, with lifetimes that follow from declaration order?

## 7. Sources

Checked on 2026-11-30:

- C++ Core Guidelines (isocpp.github.io/CppCoreGuidelines): I.3, I.25, C.67, C.120 to C.122,
  C.129, C.132, C.139 (titles as quoted).
- cppreference: default comparisons, aggregate initialisation, `std::is_trivially_copyable`.
- Assembly produced on Compiler Explorer with GCC 16.2, Clang 23.1 and MSVC 19.51 for the strong-type
  function pair and for the three devirtualisation cases in section 4; both examples were compiled
  with warnings as errors on the three compilers (and libc++) and run, also under AddressSanitizer
  and UndefinedBehaviorSanitizer.
