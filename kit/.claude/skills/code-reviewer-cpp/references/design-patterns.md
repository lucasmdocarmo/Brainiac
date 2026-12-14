# Design Patterns in Modern C++ (and when they are over-engineering)

The GoF catalog was written for 1994 C++. Modern C++ replaces half the patterns with language
features and reshapes the rest. Teach the modern form, name the classic form (legacy code and
the literature speak it), and always state the cost after the optimizer - measured, or checked in
the generated code, not assumed.

## The substitution table (classic → modern)

| Classic pattern | Modern C++ default | Why |
|---|---|---|
| Strategy | `std::function`, template parameter, or concept-constrained callable | A virtual strategy costs an indirect call and usually a separately allocated object; a template strategy is resolved at compile time and can be inlined |
| Iterator | Ranges/iterators built in; `std::ranges` views | Language-level |
| Observer | Signal/slot or explicit callback registry with lifetime discipline (see below) | The classic form's hard part - unsubscription and dangling observers - is a lifetime problem, solve it as one |
| Command | Lambda + queue (`std::move_only_function`, C++23, for owning, move-only work items; in libstdc++ 12 and MSVC 19.32, not in libc++ 23) | A command class is a closure spelled by hand |
| Factory Method | Free function returning `std::unique_ptr<Interface>` or a value | Ownership visible in the signature |
| Abstract Factory | Rarely needed; a struct of factory callables or a template policy | Full AF hierarchies are usually over-engineering |
| Singleton | Almost always a defect (Core Guidelines I.3, "Avoid singletons"): hidden global, untestable, subject to the static initialization order fiasco (mechanism and the ranked fixes: `compiler-internals.md`). If unavoidable: `inline constexpr` (C++17) when the value is compile-time, else a Meyers singleton (`static` local - initialization is thread-safe since C++11, at the cost of a guard check per call and a destruction-order dependency), and inject it anyway | Prefer explicit construction at `main` + dependency injection |
| Visitor | `std::variant` + `std::visit` (C++17, with a hand-written `overloaded` lambda set; the standard library has none) for closed sets; classic double-dispatch visitor only for open hierarchies | Variant visitation is value-based and checked for exhaustiveness at compile time; the alternatives live inside the variant, not behind a pointer |
| Decorator | Composition of values / CRTP mixins; runtime decorator only over a stable interface | Runtime chains of heap-allocated decorators cost a pointer chase per layer |
| Template Method | CRTP (compile-time) or NVI (non-virtual interface: public non-virtual calls private virtual; H. Sutter, "Virtuality", C/C++ Users Journal, 2001) | CRTP removes dispatch; NVI keeps the invariant enforcement at the base |

## The patterns that are genuinely C++ architecture tools

### PIMPL (compilation firewall)
`class Widget { public: /* API */ private: struct Impl; std::unique_ptr<Impl> p_; };`
Buys: header dependency isolation (build time), ABI stability (layout hidden), true encapsulation.
Costs: one heap allocation per object, one pointer chase per member access, out-of-line special
members. Verdict: at ABI edges and heavy-dependency headers yes; on hot-path value types no.

### Type erasure (the stable-boundary workhorse)
Own the interface without owning the hierarchy: `std::function`, `std::any`, or a hand-rolled
small-buffer-optimized erased type (vtable-in-struct or classic virtual box). This is how a
library accepts "anything callable/drawable/loggable" without forcing inheritance on callers -
the C++ answer to duck typing, paid for with one indirect call and possibly one allocation. The
standard only recommends that `std::function` and `std::any` avoid allocating for small objects;
it guarantees no allocation failure only for a function pointer or a `std::reference_wrapper`
target ([func.wrap.func.con]). Measured buffer sizes are in `cpp-hot-path-semantics.md`. Use at
module boundaries; inside a module, templates.

### CRTP / static polymorphism
`template <class Derived> struct Base { void run() { static_cast<Derived*>(this)->step(); } };`
Customization resolved at compile time when the set of variants is known then: no dispatch, and
the call can be inlined (check the generated code). C++23 deducing `this` simplifies it. Cost:
code size per instantiation, template error messages, everything in headers.

### Policy-based design
Behavior slots as template parameters (`template <class Alloc, class Lock> class Pool`). The
architecture form of "make the design decisions explicit and swappable at compile time." Each
policy multiplies the number of distinct types, so keep the count small (two or three is a rule
of thumb, not a measured limit); beyond that, configuration structs.

### Dependency injection without a framework
Constructor injection of interfaces (`Service(Repo&, Clock&, Bus&)`), wired explicitly in a
composition root at `main`. No container is needed for this: the composition root shows the
object graph in code, and a missing dependency is a compile error instead of a failure at start-up.
Test seams follow: pass fakes.

### Observer done safely (the lifetime version)
The design problem is never notification, it is *unsubscription and dangling observers*. Options,
in order of preference: (1) owning registry of `std::weak_ptr` callbacks, lazily pruned;
(2) subscription RAII tokens whose destructor unsubscribes; (3) single-threaded confinement of the
whole event system. Boost.Signals2 is an existing implementation of the first two: a slot can
track objects held by `shared_ptr` and disconnects when one of them expires, and a
`scoped_connection` disconnects in its destructor. Never raw observer pointers with manual unsubscribe across threads - that is a
use-after-free with extra steps.

## SOLID, translated honestly to C++

- **S**: a class = one invariant cluster. C++ addition: one *ownership* responsibility per type.
- **O**: extension points are template parameters, callables, and variants - not deep inheritance.
- **L**: substitutability is behavioural (Liskov and Wing, "A Behavioral Notion of Subtyping",
  1994): a subtype method may not signal more exceptions than the supertype's, and any property
  proved about the supertype must hold. Complexity promises belong to the same contract; a
  subclass that turns O(1) into O(n) or starts throwing violates it.
- **I**: fat interfaces force fat mocks and fat recompiles; split by client need. In C++ interface
  segregation also cuts build-dependency fan-out.
- **D**: depend on abstractions the *high-level* module owns - which is exactly the inward
  dependency rule of hexagonal architecture; concepts count as abstractions.

## Over-engineering detector (Reviewer checklist)

Flag these in review, with the simpler replacement:

- An interface with exactly one production implementation and no test seam need → concrete class.
- A factory that news one type → constructor call.
- A singleton → parameter.
- Deep inheritance for code reuse → composition; for variation → variant/CRTP.
- A pattern named in a class (`OrderStrategyFactoryImpl`) → smell of pattern-first design; design
  from forces, let patterns emerge and stay unnamed.
- Virtual dispatch on a million-calls/sec path when the variant set is closed → variant or CRTP,
  with a measurement of both (the cost is the lost inlining and, when the target varies, the
  mispredictions: `cpp-hot-path-semantics.md`).

The teaching frame: a pattern is a *named trade-off*, not a merit badge. Every application of one
must be answerable with "what force pays for this indirection?"
