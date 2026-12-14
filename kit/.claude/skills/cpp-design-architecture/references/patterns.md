# Design patterns as written in modern C++

The classic catalogue was written for C++ without lambdas, `std::variant`, move semantics or smart
pointers. The baseline's substitution table says which language feature replaced which pattern
(`.claude/skills/advanced-cpp-engineering/references/design-patterns.md`); this file gives each one
as compiled code with its performance note, and names the lifetime traps that the classic
descriptions leave out. The template machinery underneath (CRTP, deducing `this`, policies,
`std::visit` code generation, hand-written type erasure) is in
`.claude/skills/cpp-templates-generic-programming/SKILL.md`.

## Contents

1. Strategy: a callable, chosen at compile time or stored
2. Visitor: `std::variant` for a closed set
3. Observer: the lifetime problem, solved as one
4. Type erasure: value semantics for an open set
5. Factory: `std::unique_ptr` and explicit registration
6. RAII guards: clean-up and rollback
7. The others, briefly
8. Sources

## 1. Strategy: a callable, chosen at compile time or stored

The strategy is "any callable with this signature". On the hot path it is a template parameter
constrained by a concept; where it is chosen from configuration and stored, it is a type-erased
wrapper.

```cpp
// C++20
#include <cassert>
#include <concepts>
#include <cstdint>
#include <functional>
#include <span>
#include <utility>
#include <vector>

// Money in hundredths of a cent: integer arithmetic, no rounding drift.
using Money = std::int64_t;

struct Fill {
    std::int64_t qty;
    Money price;
};

// The strategy is any callable that maps a fill to a fee.
template <class F>
concept FeeModel = std::regular_invocable<const F&, const Fill&> &&
                   std::same_as<std::invoke_result_t<const F&, const Fill&>, Money>;

// Hot path: the fee model is a template parameter, so the call can be inlined into the loop.
template <FeeModel Fee>
Money total_fees(std::span<const Fill> fills, const Fee& fee) {
    Money sum = 0;
    for (const Fill& f : fills) sum += fee(f);
    return sum;
}

struct PerShare {
    Money per_share;
    Money operator()(const Fill& f) const { return f.qty * per_share; }
};

struct Tiered {
    std::int64_t threshold;
    Money low, high;
    Money operator()(const Fill& f) const { return f.qty * (f.qty < threshold ? low : high); }
};

// Cold path: the model is chosen from configuration at start-up and stored.
// std::function costs an indirect call per invocation and may allocate when it is assigned.
class Account {
public:
    explicit Account(std::function<Money(const Fill&)> fee) : fee_(std::move(fee)) {}
    Money fee_for(const Fill& f) const { return fee_(f); }

private:
    std::function<Money(const Fill&)> fee_;
};

int main() {
    const std::vector<Fill> fills{{100, 1'000'000}, {2'500, 990'000}, {40, 1'010'000}};
    assert(total_fees(fills, PerShare{30}) == (100 + 2'500 + 40) * 30);
    assert(total_fees(fills, Tiered{1'000, 30, 20}) == 100 * 30 + 2'500 * 20 + 40 * 30);
    // A lambda is a strategy too; capturing state is fine.
    const Money rebate = static_cast<Money>(fills.size()) + 2;  // run-time state
    assert(total_fees(fills, [rebate](const Fill& f) { return -f.qty * rebate; }) == -2'640 * 5);

    const Account acct{Tiered{1'000, 30, 20}};
    assert(acct.fee_for(fills[1]) == 2'500 * 20);
}
```

**Performance note.** Compiled with GCC 16.2 at `-O2`, `total_fees` instantiated with `PerShare`
is a loop of a load, an `imul` and an `add`: the strategy disappeared. The same loop over a
`const std::function<Money(const Fill&)>&` tests that the function is not empty and makes a
`call` through a pointer for every element. When the strategy comes from configuration, choose it
once outside the loop and call a template instantiation:
`cfg.tiered ? total_fees(fills, Tiered{...}) : total_fees(fills, PerShare{...})` dispatches once
per batch instead of once per fill. Each additional strategy type is one more instantiation of the
loop (code size); keep the set small.

## 2. Visitor: `std::variant` for a closed set

When the set of types is closed (the messages of one protocol, the states of one machine), the
alternatives go in a `std::variant` and the operations are overload sets. Adding an operation needs
no change to the types; forgetting a case is a compile error.

```cpp
// C++20
#include <array>
#include <cassert>
#include <cstdint>
#include <variant>
#include <vector>

struct AddOrder { std::uint64_t id; std::int64_t price; std::int32_t qty; bool buy; };
struct CancelOrder { std::uint64_t id; };
struct TradeReport { std::uint64_t id; std::int32_t qty; };
using Message = std::variant<AddOrder, CancelOrder, TradeReport>;

// One call operator per alternative; the set is closed, so the compiler checks coverage.
template <class... F> struct Overloaded : F... { using F::operator()...; };

struct Counters { std::int64_t adds = 0, cancels = 0, traded = 0; };

void apply(Counters& c, const Message& m) {
    std::visit(Overloaded{
                   [&](const AddOrder&) { ++c.adds; },
                   [&](const CancelOrder&) { ++c.cancels; },
                   [&](const TradeReport& t) { c.traded += t.qty; },
               },
               m);
}

// The same dispatch written as a switch on index(): every case is visible to the optimiser,
// and the alternative is read with get_if, which cannot throw.
void apply_switch(Counters& c, const Message& m) {
    switch (m.index()) {
    case 0: ++c.adds; break;
    case 1: ++c.cancels; break;
    case 2: c.traded += std::get_if<TradeReport>(&m)->qty; break;
    default: break;  // valueless_by_exception: unreachable when no alternative throws on move
    }
}

int main() {
    // The variant stores the largest alternative in place plus an index; no allocation per message.
    static_assert(sizeof(Message) >= sizeof(AddOrder));
    std::vector<Message> log{AddOrder{1, 100, 10, true}, TradeReport{1, 4}, CancelOrder{1}};
    Counters a, b;
    for (const Message& m : log) { apply(a, m); apply_switch(b, m); }
    assert(a.adds == 1 && a.cancels == 1 && a.traded == 4);
    assert(b.adds == a.adds && b.cancels == a.cancels && b.traded == a.traded);
}
```

What was checked, and what follows:

- **Coverage is checked only while every handler names its type.** Removing the `CancelOrder` lambda
  makes `std::visit` fail to compile on GCC 16.2, Clang 23.1 and MSVC 19.51. A catch-all
  `[](const auto&) {}` removes that check; use one only where ignoring new alternatives is the
  intended behaviour.
- **Every element is as large as the largest alternative.** `sizeof(Message)` is 32 bytes on
  libstdc++, libc++ and the Microsoft STL (the 24-byte `AddOrder` plus the index, padded). Adding
  one alternative holding a 256-byte snapshot makes every message 264 bytes on all three, including
  the 8-byte cancels. Keep large payloads out of the hot variant (a separate channel, or an index
  into a pool).
- **The dispatch code depends on the library and the number of alternatives**: compare chains,
  jump tables, or a table of function pointers that blocks inlining. The measurements are in
  `.claude/skills/cpp-templates-generic-programming/references/static-dispatch.md`, section 5; the
  `switch` on `index()` above keeps every case visible to the optimiser on all three.
- **State machines are the same tool.** The states are alternatives; a transition is an overload
  `State on(const Current&, const Event&)` that returns the next state; the machine stores one
  `State` in place, with no allocation and no virtual call. A combination with no overload is
  either a compile error or, with a constrained catch-all, an explicit "unsupported transition"
  branch.
- **For an open hierarchy** (types added by other libraries), the classic double-dispatch visitor
  remains, with its cost: two indirect calls per visit, and the visitor interface must change when a
  type is added. *Modern C++ Design* (chapter 10) builds an "acyclic" variant that removes that
  coupling with `dynamic_cast`, which adds a run-time type check per visit; measure it before using
  it on a hot path.

## 3. Observer: the lifetime problem, solved as one

Notification is a loop. The design work is in the lifetimes:

1. **An observer is destroyed while still subscribed**: the next notification calls into freed memory.
2. **The subject is destroyed first**: a later unsubscribe through a stored subject pointer writes
   into freed memory.
3. **Re-entrancy**: a slot that subscribes, unsubscribes or destroys another observer while the
   subject is iterating its list invalidates the iterator, or destroys the very callable that is
   running.
4. **Threads**: notification racing with unsubscription. Boost.Signals2 documents that a slot can
   still be running after a concurrent `disconnect()` returns.
5. **Ownership the wrong way round**: a subject that stores `std::shared_ptr`s to its observers keeps
   closed views alive for ever.

A single-threaded design that closes 1 to 3 and 5:

```cpp
// C++17
#include <algorithm>
#include <cassert>
#include <cstdint>
#include <functional>
#include <memory>
#include <utility>
#include <vector>

// Single-threaded signal. Connections are RAII tokens; either side may be destroyed first;
// slots may connect or disconnect (themselves or others) while the signal is being emitted.
template <class... Args>
class Signal {
    struct Slot {
        std::uint64_t id;
        std::function<void(Args...)> fn;
        bool live;
    };
    struct State {
        std::vector<Slot> slots;
        std::vector<Slot> pending;  // connected during an emission; merged afterwards
        std::uint64_t next_id = 1;
        int depth = 0;              // nesting of emit() calls
        bool dirty = false;         // some slot was disconnected during an emission

        void disconnect(std::uint64_t id) {
            for (auto* v : {&slots, &pending})
                for (Slot& s : *v)
                    if (s.id == id) s.live = false;
            dirty = true;
            if (depth == 0) compact();
        }
        void compact() {
            for (Slot& s : pending) slots.push_back(std::move(s));
            pending.clear();
            slots.erase(std::remove_if(slots.begin(), slots.end(), [](const Slot& s) { return !s.live; }),
                        slots.end());
            dirty = false;
        }
    };

public:
    class [[nodiscard]] Connection {
    public:
        Connection() = default;
        Connection(Connection&& other) noexcept
            : state_(std::move(other.state_)), id_(std::exchange(other.id_, 0)) {}
        Connection& operator=(Connection&& other) noexcept {
            if (this != &other) {
                disconnect();
                state_ = std::move(other.state_);
                id_ = std::exchange(other.id_, 0);
            }
            return *this;
        }
        Connection(const Connection&) = delete;
        Connection& operator=(const Connection&) = delete;
        ~Connection() { disconnect(); }

        void disconnect() noexcept {
            // weak_ptr: a connection that outlives its signal does nothing.
            if (auto s = state_.lock()) s->disconnect(id_);
            state_.reset();
        }

    private:
        friend class Signal;
        Connection(std::weak_ptr<State> s, std::uint64_t id) : state_(std::move(s)), id_(id) {}
        std::weak_ptr<State> state_;
        std::uint64_t id_ = 0;
    };

    template <class F>
    Connection connect(F&& f) {
        const std::uint64_t id = state_->next_id++;
        auto& target = state_->depth > 0 ? state_->pending : state_->slots;
        target.push_back(Slot{id, std::forward<F>(f), true});
        return Connection{state_, id};
    }

    void emit(Args... args) {
        State& st = *state_;
        ++st.depth;
        // Index loop over the size at entry: slots connected now go to `pending`,
        // so `slots` is never reallocated while one of its elements is running.
        const std::size_t n = st.slots.size();
        for (std::size_t i = 0; i < n; ++i)
            if (st.slots[i].live) st.slots[i].fn(args...);
        if (--st.depth == 0 && (st.dirty || !st.pending.empty())) st.compact();
    }

private:
    std::shared_ptr<State> state_ = std::make_shared<State>();
};

int main() {
    Signal<int> price_changed;
    int seen_a = 0, seen_b = 0, seen_late = 0;

    auto a = price_changed.connect([&](int p) { seen_a += p; });
    Signal<int>::Connection b;
    Signal<int>::Connection late;
    b = price_changed.connect([&](int p) {
        seen_b += p;
        b.disconnect();                                                    // removes itself mid-emission
        late = price_changed.connect([&](int q) { seen_late += q; });       // added mid-emission
    });

    price_changed.emit(10);  // a and b run; late is not called in this emission
    price_changed.emit(1);   // a and late run; b is gone
    assert(seen_a == 11 && seen_b == 10 && seen_late == 1);

    {
        Signal<int> short_lived;
        a = short_lived.connect([&](int) {});
    }            // the signal dies first
    a.disconnect();  // safe: the weak_ptr has expired
}
```

How each hazard is closed: the `Connection` token disconnects in its destructor (1); it holds a
`std::weak_ptr` to the signal's state, so a token that outlives its signal does nothing (2);
disconnection during an emission only marks the slot, new slots wait in `pending`, and the vector
is compacted after the outermost emission, so the running callable is never moved or destroyed (3);
the signal owns callables, never the observers (5). `Connection` is `[[nodiscard]]` because
discarding the token disconnects at once. The rules for adding and removing slots during an emission
are the same ones Boost.Signals2 documents: a slot connected during an invocation is not run in it,
and a slot disconnected during it is not run if it has not run yet.

**Performance note.** Emission costs a flag test and an indirect call per slot. Connecting may
allocate: the slot vector grows, and `std::function` allocates for a callable that does not fit its
in-place buffer (libstdc++ keeps only trivially copyable callables of up to 16 bytes in place;
`.claude/skills/cpp-memory-allocators/references/allocation-cost-and-detection.md`). Connect at
start-up, emit on the hot path. For hazard 4, do not call observers on another thread at all: send
the event through a queue to the thread that owns the observer
(`low-latency-architecture.md`, section 2). Boost.Signals2 is the thread-safe option for
non-critical paths; its documentation says each signal has a mutex locked by every call, and each
connection has one more.

## 4. Type erasure: value semantics for an open set

When types come from elsewhere and should not inherit from your base class, wrap them in a value
type that stores "anything with this interface":

```cpp
// C++20
#include <cassert>
#include <concepts>
#include <memory>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

// What a sink must offer. The types below never inherit from anything.
template <class T>
concept SinkLike = std::move_constructible<T> && requires(T& t, std::string_view line) {
    { t.write(line) } -> std::same_as<void>;
};

// A value type that holds any SinkLike: callers keep value semantics, implementers keep
// their own types. Cost: one allocation per Sink and one indirect call per write.
class Sink {
public:
    template <SinkLike T>
        requires(!std::same_as<std::remove_cvref_t<T>, Sink>)
    explicit Sink(T sink) : self_(std::make_unique<Model<T>>(std::move(sink))) {}

    void write(std::string_view line) { self_->write(line); }

private:
    struct Concept {
        virtual ~Concept() = default;
        virtual void write(std::string_view) = 0;
    };
    template <class T>
    struct Model final : Concept {
        explicit Model(T t) : impl(std::move(t)) {}
        void write(std::string_view line) override { impl.write(line); }
        T impl;
    };
    std::unique_ptr<Concept> self_;
};

struct MemorySink {
    std::vector<std::string>* lines;
    void write(std::string_view line) { lines->emplace_back(line); }
};

struct CountingSink {
    int* count;
    void write(std::string_view) { ++*count; }
};

int main() {
    std::vector<std::string> captured;
    int count = 0;
    std::vector<Sink> sinks;  // heterogeneous, by value, move-only
    sinks.emplace_back(MemorySink{&captured});
    sinks.emplace_back(CountingSink{&count});
    for (Sink& s : sinks) s.write("session up");
    assert(captured.size() == 1 && captured[0] == "session up" && count == 1);
}
```

`Sink` itself satisfies `SinkLike`, which is why the constructor excludes it: otherwise a `Sink`
could wrap another `Sink`, adding an allocation and an indirection per layer.

**Performance note.** One allocation per object and one indirect call per operation: the right
price at a module boundary or for a handful of long-lived objects, the wrong one per message. The
allocation can go (a buffer inside the wrapper with a manual vtable), and the call can be made
non-owning (a function reference); both, with their measured in-place limits for `std::function`,
`std::move_only_function` and `std::copyable_function`, are in
`.claude/skills/cpp-templates-generic-programming/references/type-erasure.md`.

## 5. Factory: `std::unique_ptr` and explicit registration

A factory that creates a polymorphic object returns `std::unique_ptr<Base>`: ownership is in the
type, and the caller can still move it into a `std::shared_ptr` if it must share. A factory for a
value type returns the value.

```cpp
// C++17
#include <cassert>
#include <functional>
#include <map>
#include <memory>
#include <string>
#include <string_view>
#include <utility>

struct VenueConfig {
    std::string host;
    int port = 0;
};

class Venue {
public:
    virtual ~Venue() = default;
    virtual std::string_view name() const = 0;
    virtual bool connect() = 0;

protected:
    Venue() = default;
    // C.67: copying through a base reference would slice, so it is not public.
    Venue(const Venue&) = default;
    Venue& operator=(const Venue&) = default;
};

class SimVenue final : public Venue {
public:
    explicit SimVenue(const VenueConfig& cfg) : port_(cfg.port) {}
    std::string_view name() const override { return "sim"; }
    bool connect() override { return port_ > 0; }

private:
    int port_;
};

class Factory {
public:
    // Stateless makers are plain function pointers: no allocation, nothing to capture.
    using Maker = std::unique_ptr<Venue> (*)(const VenueConfig&);

    // Keys are owned strings; std::less<> allows lookup by string_view without a temporary.
    bool add(std::string kind, Maker make) { return makers_.emplace(std::move(kind), make).second; }

    [[nodiscard]] std::unique_ptr<Venue> make(std::string_view kind, const VenueConfig& cfg) const {
        const auto it = makers_.find(kind);
        return it == makers_.end() ? nullptr : it->second(cfg);
    }

private:
    std::map<std::string, Maker, std::less<>> makers_;
};

int main() {
    // Registration happens here, in the composition root, not in static initialisers.
    Factory factory;
    if (!factory.add("sim", [](const VenueConfig& c) -> std::unique_ptr<Venue> {
            return std::make_unique<SimVenue>(c);
        }))
        return 1;  // a second registration under the same key is refused

    const std::string kind = "sim";  // the key may come from a temporary or a config file
    std::unique_ptr<Venue> v = factory.make(kind, VenueConfig{"localhost", 9000});
    if (!v || !v->connect()) return 1;  // the calls stay outside assert: NDEBUG must not remove them
    assert(v->name() == "sim");
    const std::unique_ptr<Venue> unknown = factory.make("fix", VenueConfig{});
    assert(unknown == nullptr);
}
```

Design notes:

- **Own the keys.** A registry keyed by `std::string_view` dangles as soon as a key came from a
  temporary or a configuration buffer that is later freed; `std::map<std::string, ..., std::less<>>`
  owns its keys and still accepts a `string_view` for lookup (heterogeneous lookup, C++14).
- **Register explicitly, in the composition root.** Self-registration from static initialisers in
  each implementation file depends on initialisation order across translation units, and on the
  object file being linked at all: the GNU linker takes a member out of a static archive only to
  resolve a symbol that is still undefined, so an implementation file that nobody references by name
  is silently left out.
- **Report "unknown kind" as a value** (`nullptr` here, or `std::expected` in C++23) unless the
  layer's strategy is exceptions; it is an expected outcome of reading configuration.
- **Performance note.** Creation allocates and belongs at start-up. After creation every call is
  virtual; a caller that knows the concrete type (and a `final` class) gets direct calls
  (`values-and-interfaces.md`, section 4). For objects created per message, a factory returning a
  `std::variant` of the concrete types avoids both the allocation and the virtual call.

## 6. RAII guards: clean-up and rollback

A guard runs an action when its scope ends, on every path out of it, including exceptions. The
same shape gives all-or-nothing updates: register the undo, do the work, dismiss the undo when
everything succeeded.

```cpp
// C++17
#include <cassert>
#include <map>
#include <stdexcept>
#include <string>
#include <type_traits>
#include <utility>

// Runs a clean-up action when the scope ends, unless dismissed. The action must not throw:
// it runs from a destructor, and destructors are noexcept by default.
template <class F>
class [[nodiscard]] ScopeExit {
    static_assert(std::is_nothrow_invocable_v<F&>, "the exit action must be noexcept");

public:
    explicit ScopeExit(F f) noexcept(std::is_nothrow_move_constructible_v<F>) : f_(std::move(f)) {}
    ScopeExit(const ScopeExit&) = delete;
    ScopeExit& operator=(const ScopeExit&) = delete;
    ~ScopeExit() {
        if (active_) f_();
    }
    void dismiss() noexcept { active_ = false; }

private:
    F f_;
    bool active_ = true;
};

// Two indexes that must agree. Adding to both is all-or-nothing.
struct Registry {
    std::map<int, std::string> by_id;
    std::map<std::string, int> by_name;

    void add(int id, const std::string& name) {
        // Not a structured binding: a lambda may capture one only from C++20.
        const auto added = by_id.emplace(id, name);
        if (!added.second) throw std::invalid_argument("duplicate id");
        ScopeExit undo{[&]() noexcept { by_id.erase(added.first); }};  // rollback if anything below throws
        if (!by_name.emplace(name, id).second) throw std::invalid_argument("duplicate name");
        undo.dismiss();  // commit
    }
};

int main() {
    Registry r;
    r.add(1, "XNAS");
    bool threw = false;
    try {
        r.add(2, "XNAS");  // second insert fails: the first must be undone
    } catch (const std::invalid_argument&) {
        threw = true;
    }
    assert(threw);
    assert(r.by_id.size() == 1 && r.by_name.size() == 1);
}
```

Notes:

- **The action must be `noexcept`.** It runs from a destructor; an exception escaping it while
  another exception is in flight calls `std::terminate`. The `static_assert` turns that into a
  compile error.
- **A C++17 trap found while compiling this example**: capturing a structured binding in a lambda is
  valid only from C++20 (cppreference, structured binding declaration). In C++17 mode Clang 23.1
  reports it as a C++20 extension (an error under `-Werror`); GCC 16.2 accepted it with
  `-Wpedantic` and no diagnostic. Code that must build on both, below C++20, does not capture
  bindings.
- **Library versions.** `std::experimental::scope_exit`, `scope_fail` and `scope_success` (Library
  Fundamentals TS v3, `<experimental/scope>`) are not in C++23 or the C++26 draft; on 2026-11-30 the
  header exists in libstdc++ (GCC 16.2, and the libstdc++ 15 that Compiler Explorer's Clang 23.1
  uses) and not in libc++ 23 or MSVC 19.51. Boost.Scope (since Boost 1.85) provides `scope_exit`,
  `scope_success`, `scope_fail`, `defer_guard` and `unique_resource` and documents them as similar
  to the TS components. Without either, the dozen lines above are enough.
- **Performance note.** The guard holds the callable and a flag; once inlined, clean-up is a test of
  that flag at scope exit. There is no allocation. On a hot path, check the assembly as for any
  other abstraction.

## 7. The others, briefly

| Pattern | Modern form | Where it is covered |
|---|---|---|
| Command | for a closed set of commands, a `std::variant` of plain structs in a bounded queue: no allocation, and the queue doubles as a replay log; for an open set, `std::move_only_function` (C++23, not in libc++ 23.1) | `low-latency-architecture.md`, sections 2 and 5 |
| State | `std::variant` of state structs, transitions as overloads | section 2 above |
| Template method | non-virtual interface (a public non-virtual function calling private virtual steps) when the steps vary at run time; CRTP or deducing `this` (C++23) when they are fixed at compile time | baseline design patterns; `.claude/skills/cpp-templates-generic-programming/references/static-dispatch.md` |
| Decorator | composition of values known at compile time (a wrapper template); a run-time chain of heap objects only at a coarse boundary | baseline design patterns |
| Singleton | avoid (I.3); pass the object from the composition root | below |

What to know about singletons in code that already has them:

- **Initialisation of a function-local static is thread-safe and happens once** (since C++11), so
  the "Meyers singleton" needs no lock. Each call still loads and tests a guard byte; GCC 16.2 at
  `-O2` calls `__cxa_guard_acquire` only while that byte says "not yet initialised".
- **Destruction order is the reverse of construction completion** (cppreference, `std::exit`). A
  singleton used from another static object's destructor may already be destroyed, which is
  undefined behaviour; *Modern C++ Design* (chapter 6) calls this the dead-reference problem. The
  design fix is to give the shared object a lifetime owned by `main`.
- **Double-checked locking written with a plain or `volatile` pointer is a data race** under the C++11
  memory model; `volatile` gives no ordering between threads. *Modern C++ Design* (2001) predates
  the C++ memory model and suggests `volatile` as a minimum; today the answer is a function-local
  static, `std::call_once`, or an `std::atomic` pointer with acquire and release
  (`.claude/skills/cpp-lock-free-concurrency/references/memory-model.md`).

## 8. Sources

Checked on 2026-11-30:

- cppreference: `std::variant`, `std::visit`, `std::function`, `std::unique_ptr`, heterogeneous
  lookup in associative containers, structured binding declaration (capture by lambdas only since
  C++20), lambda expressions, storage duration (thread-safe static initialisation), `std::exit`
  (destruction order), `std::experimental::scope_exit` (Library Fundamentals TS v3).
- Boost 1.92.0 documentation: Boost.Scope (overview), Boost 1.85.0 release notes (Scope added),
  Boost.Signals2 "Thread-Safety".
- GNU ld manual, command-line options: archives are searched for members that define symbols still
  undefined.
- C++ Core Guidelines: I.3, C.67.
- Compiled with warnings as errors on GCC 16.2, Clang 23.1 (libstdc++ and libc++) and MSVC 19.51,
  and run, also under AddressSanitizer and UndefinedBehaviorSanitizer: all six examples. Also run on
  Compiler Explorer: the strategy loop's assembly (GCC 16.2, `-O2`), the missing-handler compile
  error (three compilers), `sizeof` of the message variants (three libraries), the
  `<experimental/scope>` probe (four library configurations).
- Books consulted for topics: *Software Architecture with C++* (chapter 6), *Clean C++* (chapter 9),
  *Modern C++ Design* (chapters 6 and 10), *Introduction to C++ for Financial Engineers*
  (chapter 8). Errors found in them are listed in the kit's review log for this skill.
