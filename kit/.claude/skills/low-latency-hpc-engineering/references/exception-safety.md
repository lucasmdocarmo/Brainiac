# Exception Safety and Error Propagation

Exception safety is a property of an *operation*, stated as a guarantee about what is true if that
operation throws. It is not a coding style and not an opinion about whether to use exceptions. A
codebase compiled with `-fno-exceptions` still needs the same reasoning under a different
propagation mechanism.

## The four guarantees (Abrahams)

| Guarantee | Contract if an exception propagates out | Typical cost |
|---|---|---|
| **Nothrow / nofail** | The operation cannot throw. Declared `noexcept`. | Free; constrains the implementation |
| **Strong** | State is exactly as before the call. Commit-or-rollback. | Usually a temporary + swap |
| **Basic** | All invariants hold, nothing leaks, values may have changed. | Cheap; the default target |
| **None** | Anything. | Unacceptable in shipped code |

**Basic is the floor, strong is a design choice.** Strong for anything a caller might retry or roll
back; basic for everything else. Strong is not free - `vector::push_back`'s strong guarantee is
exactly why a non-`noexcept` move degrades to copy (see `value-semantics-and-lifetime.md`).

Where the standard library commits (container requirements, C++11 and later):
`vector::push_back`/`emplace_back` is strong when `T` is copy-insertable or its move constructor is
`noexcept`; `vector::insert` anywhere else, or of several elements, is strong only for exceptions
that do not come from `T`'s copy/move constructor or assignment, and basic otherwise;
`vector::erase` throws only if `T`'s (move) assignment throws; `swap` on standard containers does
not throw (associative containers: unless swapping the comparison object throws; `std::array`
swaps element by element and can); single-element `insert`/`emplace` on `list` and on the
associative containers is strong.

## The mandatory nothrow set

These must never throw, and the language enforces it by calling `std::terminate` if they do:

- **Destructors** are implicitly `noexcept` since C++11 (unless a base or member destructor is
  `noexcept(false)`), so an exception leaving one terminates the process whether or not the stack
  is unwinding. GCC 16.2 (`-Wterminate`), Clang 23.1 (`-Wexceptions`) and MSVC 19.51 (C4297) warn
  about a `throw` written directly in one. If cleanup can fail (a `close()` that reports an error), the
  class needs an explicit `commit()`/`flush()` the caller can call and handle; the destructor
  swallows or logs.
- **Move constructor and move assignment** should be `noexcept` for the performance contract above.
- **`swap`** should be `noexcept` - copy-and-swap and strong-guarantee assignment both depend on it.
- **Deallocation functions** and anything called during unwinding.
- Anything declared `noexcept`: violating it calls `std::terminate`, and whether the stack is
  unwound first is implementation-defined, so destructors may never run.

`noexcept(expr)` the operator asks the question; `noexcept(bool)` the specifier answers it
conditionally, here inside a template over `T`:
`void f() noexcept(std::is_nothrow_move_constructible_v<T>);`

## RAII: the only scalable mechanism

Exception safety is not achieved by writing `try`/`catch` at each call site. It is achieved by
having no raw resource-owning code between acquisition and release. Every `try`/`catch` whose only
job is cleanup is a missing RAII type.

The four forms worth having in a codebase (C++17; a fragment from inside a function, where
`ScopeGuard` is your own class template that runs a callable in its destructor and `rollback` is a
`noexcept` function):

```cpp
struct FileCloser {   // for files opened for reading: a failed close loses no data, so its result is dropped
  void operator()(std::FILE* f) const noexcept { static_cast<void>(std::fclose(f)); }
};
std::unique_ptr<std::FILE, FileCloser> f{std::fopen(path, "r")};   // C handle; deleter runs only if non-null
std::unique_lock lk{m};                                            // std wrapper
auto guard = ScopeGuard{[&]{ rollback(); }};                       // scope guard
std::vector<T> buf;                                                // container
```

The deleter is a small class, not `decltype(&std::fclose)`: taking the address of a standard
library function is not permitted in general (C++20 [namespace.std]), and GCC 16.2 warns
(`-Wignored-attributes`) because the function-pointer type drops `fclose`'s attributes. MSVC 19.51
at `/W4 /WX` rejects `std::fopen` itself (C4996) unless `_CRT_SECURE_NO_WARNINGS` is defined.

A commit/rollback guard rolls back on **every** exit that did not commit - an exception, an early
`return`, or simply reaching the end of the scope. The destructor therefore tests one thing, the
commit flag:

```cpp
// C++17
class Transaction {
  bool committed_ = false;
  void rollback() noexcept;   // noexcept: it runs in the destructor, possibly during unwinding
public:
  Transaction() = default;
  Transaction(const Transaction&) = delete;             // two owners would roll back twice
  Transaction& operator=(const Transaction&) = delete;
  void commit() { committed_ = true; }                  // the real commit goes first; it may throw
  ~Transaction() {
    if (!committed_) rollback();
  }
};
```

Do not make the rollback depend on whether an exception is in flight: a guard written as
`if (!committed_ && std::uncaught_exceptions() > depth_)` silently keeps the uncommitted work when
a function returns early without calling `commit()`.

`std::uncaught_exceptions()` (C++17, note the plural - the singular `uncaught_exception()` could
not tell a new exception from one already in flight, was deprecated in C++17 and removed in C++20)
is for the different, rarer guard that must act on failure only, such as logging the state that
was being processed:

```cpp
// C++17
#include <exception>
#include <utility>

template <class F>
class ScopeFail {
  F on_failure_;
  int depth_ = std::uncaught_exceptions();
public:
  explicit ScopeFail(F f) : on_failure_(std::move(f)) {}
  ScopeFail(const ScopeFail&) = delete;
  ScopeFail& operator=(const ScopeFail&) = delete;
  ~ScopeFail() {
    // More exceptions in flight than at construction: this scope is being unwound.
    if (std::uncaught_exceptions() > depth_) on_failure_();   // on_failure_ must not throw
  }
};
```

For C APIs that write through an out-pointer, C++23 `std::out_ptr`/`std::inout_ptr` keeps the
smart pointer in charge: `create_handle(std::out_ptr(my_unique_ptr));`

## Constructors

- **A constructor that cannot establish its invariant must throw.** Two-phase construction
  (`init()` returning a bool) produces a type with a zombie state that every member function must
  then check. The class invariant is the reason the class exists.
- If a constructor throws, the destructor is **not** called, but fully-constructed members and
  bases *are* destroyed. This is precisely why each resource belongs in its own RAII member: a
  class with two raw pointers leaks the first when the second allocation throws; a class with two
  `unique_ptr` members leaks nothing, with no code written.
- A **function-try-block** on a constructor can observe a member's initialization failure but
  cannot swallow it - the exception is implicitly rethrown at the end of the handler. Use it for
  translation and logging only.
- A move constructor without `noexcept` plus `std::vector` growth is the usual reason a type
  unexpectedly copies; see `value-semantics-and-lifetime.md`.

## Getting the strong guarantee, concretely

Copy-and-swap gives strong copy assignment for free and is often the right first implementation
(a member of `Widget`, which has a `noexcept` member `swap`):

```cpp
Widget& operator=(Widget rhs) noexcept {  // by value: copy or move happens at the call boundary
  swap(rhs);                              // nothrow
  return *this;                           // rhs destroys the old state
}
```

Its cost: a unified assignment operator always constructs a new object first. Copy assignment
therefore always acquires fresh resources and can never reuse the storage the target already
holds, and move assignment pays one extra move construction. Acceptable for cold types; on hot
ones measure, and write separate copy and move assignments if the difference shows.

The general pattern for any mutating operation: **do all the work that can throw into temporaries
first, then commit with nothrow operations only** (swap, move of `noexcept` types, pointer
assignment, `std::exchange`). If the commit step can throw, there is no strong guarantee.

## Exceptions versus `std::expected`, as a cost model

- The Itanium C++ ABI model (GCC and Clang on Linux and macOS; MSVC x64 is also table-based) adds
  no instruction to the non-throwing path: no branch, no flag, no runtime check. The price is paid
  at throw time - allocating the exception object, a table lookup in `.eh_frame`/LSDA, and a
  two-phase walk of the stack by the unwinder. No figure is given here: measure a throw on the
  target before reasoning about it.
- Therefore: exceptions for *exceptional* conditions, and `std::expected`/status for conditions the
  caller routinely handles. A parse failure on untrusted input at 10⁶/s is not exceptional; a
  failed `mmap` at startup is.
- Exceptions must not cross a boundary to code that was not built to unwind: a C caller or
  callback (`extern "C"`), or a module built with a different C++ runtime or with exceptions
  disabled. Catch at the edge and translate.
- What `-fno-exceptions` actually changes (GCC 16.2 and Clang 23.1, tested): `throw` and
  `try`/`catch` in your own code are compile errors; the standard library's throwing paths end the
  program (libstdc++ calls `abort()`, or throws from its prebuilt code with no handler to reach,
  which is `std::terminate`); `operator new` still does not return null on failure (use
  `new (std::nothrow)`); and the landing pads and handler tables are no longer generated. Whether
  the non-throwing path gets faster is something to measure, not assume - the usual argument for
  the flag is determinism and binary size, not throughput.
- `-fno-rtti` (MSVC: `/GR-`) is a separate decision: it removes `typeid` and every `dynamic_cast`
  that needs run-time type information. Exception handling keeps working under it on GCC and Clang
  (the type information it needs is still generated), but libraries that use `typeid` or
  `dynamic_cast` do not; do not bundle the two flags reflexively.

## C++26 contracts, in one paragraph

C++26 is a draft, and contracts are the part its first ballot was rejected over (status in
`.claude/skills/cpp-standards/references/cpp26.md`). `pre` and `post` express preconditions and
postconditions on the declaration, `contract_assert` an assertion in the body, each evaluated with
one of four semantics (ignore, observe, enforce, quick-enforce); which one is
implementation-defined, in practice a build setting. They replace hand-rolled `assert` macros with
something the caller and tools can see. Treat as forward-looking: on 2026-11-26 only GCC 16
implements them (Clang 23.1 and MSVC 19.51 do not), so keep `assert`/`static_assert` as today's
mechanism.

## Review questions

- For each mutating public operation, what guarantee does it make - and is it written down?
- Are all destructors, moves, and swaps `noexcept`?
- Is there any `try`/`catch` whose only job is cleanup? That is a missing RAII type.
- Does any constructor leave a zombie state instead of throwing?
- Does any class own two or more raw resources directly?
- Is any commit step in a strong-guarantee operation capable of throwing?
