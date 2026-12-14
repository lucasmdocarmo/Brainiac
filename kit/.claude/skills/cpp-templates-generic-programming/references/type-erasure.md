# Type erasure without surprises: function references, in-place callables, the standard wrappers

Type erasure hides a concrete type behind a fixed interface, so code that is not a template can call
any callable or use any object that fits. It is how a hot path accepts a callback without becoming a
template, and it is where hidden allocations and indirect calls come from. Checked on 2026-11-30
against cppreference (`std::function`, `std::move_only_function`, `std::copyable_function`,
`std::function_ref`, `std::launder`), the working draft at eel.is (`func.wrap.ref`,
`func.wrap.move`), the libstdc++ commit that replaced `std::nontype` with `std::constant_wrapper` in
`function_ref` (P3948R1), and measurements on Compiler Explorer. Every block was compiled with warnings
as errors on GCC 16.2, Clang 23.1 (libstdc++ and libc++) and MSVC 19.51, run on GCC and Clang, and run
again under ASan and UBSan.

## 1. What erasure costs

| Cost | Where it comes from | How to see it |
|---|---|---|
| one indirect call per invocation | the wrapper calls through a function pointer or a vtable; the callee is not known where the call is compiled | `call`/`jmp` through a register or memory operand in the hot function; `perf stat -e branch-misses` |
| no inlining across the call | follows from the indirect call: constant propagation and vectorisation stop there | the callee's body is absent from the caller's assembly; `-Rpass-missed=inline` (Clang), `-fopt-info-inline-missed` (GCC) |
| an allocation when the callable is stored | an owning wrapper (`std::function`, `std::move_only_function`, `std::copyable_function`) keeps a callable that does not fit its in-place buffer on the heap; copying a `std::function` copies the callable, allocating again | a counting `operator new` in a test (`.claude/skills/cpp-memory-allocators/SKILL.md`); `heaptrack` or `perf` on the allocator in production |
| a dangling reference | a non-owning wrapper (`std::function_ref`, the `FunctionRef` below) points to a callable that must outlive it | ASan (`stack-use-after-scope`, `heap-use-after-free`) |

The alternatives, from cheapest: a template parameter constrained with `std::invocable` (C++20) when
the callee can be a template (no erasure at all); a non-owning function reference for a callback
parameter that is only called during the call; an in-place owning wrapper with a fixed capacity for a
stored callback; `std::function` only off the hot path. The measured in-place buffer sizes of
`std::function` (16 bytes and trivially copyable only in libstdc++, 24 in libc++, 48 in the Microsoft
STL) are in `.claude/skills/code-reviewer-cpp/references/hot-path-review.md`.

## 2. A non-owning function reference by hand (C++17)

Two pointers: one to the callable, one to a function that knows the callable's type. Nothing is
allocated, copying it copies two pointers, and calling it is one indirect call. It is the shape of the
C++26 draft's `std::function_ref` (section 4), available to any C++17 code base.

```cpp
// C++17
#include <cstddef>
#include <functional>
#include <memory>
#include <type_traits>
#include <utility>
#include <vector>

template <class Signature>
class FunctionRef;

template <class R, class... Args>
class FunctionRef<R(Args...)> {
public:
    // Binds to any callable object that outlives this reference. A plain function must be wrapped in
    // a lambda: a function pointer cannot be stored in a void pointer portably.
    template <class F,
              std::enable_if_t<!std::is_same_v<std::remove_cv_t<std::remove_reference_t<F>>, FunctionRef> &&
                                   !std::is_function_v<std::remove_reference_t<F>> &&
                                   std::is_invocable_r_v<R, F&, Args...>,
                               int> = 0>
    FunctionRef(F&& callable) noexcept  // NOLINT(google-explicit-constructor): converting by design
        : object_(std::addressof(callable)), thunk_(&call<std::remove_reference_t<F>>) {}

    R operator()(Args... args) const { return thunk_(object_, std::forward<Args>(args)...); }

private:
    template <class F>
    static R call(const void* object, Args... args) {
        // const_cast restores the callable's own constness: F is const-qualified when a const
        // callable was bound, so a const object is never modified through this pointer.
        F& callable = *static_cast<F*>(const_cast<void*>(object));
        return std::invoke(callable, std::forward<Args>(args)...);
    }

    const void* object_;
    R (*thunk_)(const void*, Args...);
};

// Not a template: one copy of this function serves every callable.
int sum_mapped(const std::vector<int>& values, FunctionRef<int(int)> map) {
    int total = 0;
    for (const int v : values) {
        total += map(v);
    }
    return total;
}

int main() {
    const std::vector<int> values{1, 2, 3};
    int calls = 0;
    const int offset = 10;
    // The lambda lives until the end of the full expression, which covers the whole call.
    const int total = sum_mapped(values, [&](int v) {
        ++calls;
        return v + offset;
    });
    static_assert(sizeof(FunctionRef<int(int)>) == 2 * sizeof(void*));
    static_assert(std::is_trivially_copyable_v<FunctionRef<int(int)>>);
    return (total == 36 && calls == 3) ? 0 : 1;
}
```

What `sum_mapped` compiled to at `-O2` (Compiler Explorer, 2026-11-30): the two members arrive in
`rsi` and `rdx` (two registers, x86-64 System V). Clang 23.1 makes one indirect call per element
(`call rbx` in the loop). GCC 16.2 compares the thunk pointer with the only thunk it has seen in the
translation unit, runs the inlined lambda body when they match and keeps `call r12` for any other
callable: speculative devirtualisation, a guess based on the callables GCC saw in this translation
unit.
Plan for one indirect call per invocation.

Rules for function references (hand-written or standard):

- Use them for parameters, not for members. A member outlives the call and usually the callable:
  `FunctionRef<void()> on_done = [&] { ... };` dangles at the end of the statement.
- Never return one, and never store one in a container.
- They are the right type for "call this during the call" callbacks on a hot path: no allocation,
  trivially copyable, passed in two registers on x86-64 System V.

## 3. An owning callable that never allocates

When the callback must be stored (a task queue, a completion handler), an owning wrapper with a fixed
in-place capacity gives `std::move_only_function`'s interface with a compile-time guarantee instead of
a library-dependent threshold: a callable that does not fit is a compile error, not a heap allocation
on the hot path.

```cpp
// C++20
#include <cstddef>
#include <cstdint>
#include <cstdlib>
#include <functional>
#include <memory>
#include <new>
#include <type_traits>
#include <utility>

template <class Signature, std::size_t Capacity = 32>
class InplaceTask;

template <class R, class... Args, std::size_t Capacity>
class InplaceTask<R(Args...), Capacity> {
    // A manual vtable: one constant table of function pointers per stored type.
    struct Ops {
        R (*invoke)(void* storage, Args&&... args);
        void (*relocate)(void* from, void* to) noexcept;  // move-construct at `to`, destroy `from`
        void (*destroy)(void* storage) noexcept;
    };

    template <class F>
    static F* object(void* storage) noexcept {
        return std::launder(static_cast<F*>(storage));
    }

    template <class F>
    static constexpr Ops ops_for{
        [](void* storage, Args&&... args) -> R { return std::invoke(*object<F>(storage), std::forward<Args>(args)...); },
        [](void* from, void* to) noexcept {
            F* source = object<F>(from);
            std::construct_at(static_cast<F*>(to), std::move(*source));  // into our own buffer
            std::destroy_at(source);
        },
        [](void* storage) noexcept { std::destroy_at(object<F>(storage)); },
    };

public:
    InplaceTask() noexcept = default;

    template <class F>
        requires(!std::is_same_v<std::remove_cvref_t<F>, InplaceTask>) && std::is_invocable_r_v<R, std::decay_t<F>&, Args...>
    InplaceTask(F&& callable) {  // NOLINT(google-explicit-constructor): converting by design
        using Stored = std::decay_t<F>;
        static_assert(sizeof(Stored) <= Capacity, "callable too large: capture less or raise Capacity");
        static_assert(alignof(Stored) <= alignof(std::max_align_t), "over-aligned callable");
        static_assert(std::is_nothrow_move_constructible_v<Stored>, "moves must not throw");
        std::construct_at(static_cast<Stored*>(static_cast<void*>(storage_)), std::forward<F>(callable));
        ops_ = &ops_for<Stored>;
    }

    InplaceTask(InplaceTask&& other) noexcept { take(other); }

    InplaceTask& operator=(InplaceTask&& other) noexcept {
        if (this != &other) {
            reset();
            take(other);
        }
        return *this;
    }

    InplaceTask(const InplaceTask&) = delete;
    InplaceTask& operator=(const InplaceTask&) = delete;
    ~InplaceTask() { reset(); }

    explicit operator bool() const noexcept { return ops_ != nullptr; }

    // Precondition: not empty (as for std::move_only_function).
    R operator()(Args... args) { return ops_->invoke(storage_, std::forward<Args>(args)...); }

private:
    void take(InplaceTask& other) noexcept {
        if (other.ops_ != nullptr) {
            other.ops_->relocate(other.storage_, storage_);
            ops_ = std::exchange(other.ops_, nullptr);
        }
    }

    void reset() noexcept {
        if (ops_ != nullptr) {
            ops_->destroy(storage_);
            ops_ = nullptr;
        }
    }

    alignas(std::max_align_t) std::byte storage_[Capacity];
    const Ops* ops_ = nullptr;
};

// Counting allocator for the test: every call of the global operator new is counted.
namespace {
std::size_t allocations = 0;
}
void* operator new(std::size_t size) {
    ++allocations;
    if (void* p = std::malloc(size == 0 ? 1 : size)) {
        return p;
    }
    throw std::bad_alloc{};
}
void operator delete(void* p) noexcept { std::free(p); }
void operator delete(void* p, std::size_t) noexcept { std::free(p); }

int main() {
    auto owned = std::make_unique<std::int64_t>(40);  // one allocation, before the measurement
    const std::size_t before = allocations;
    std::int64_t seen = 0;

    InplaceTask<void(std::int64_t)> task{[p = std::move(owned), &seen](std::int64_t delta) { seen = *p + delta; }};
    InplaceTask<void(std::int64_t)> moved{std::move(task)};  // relocated, not reallocated
    moved(2);

    const bool no_allocation = allocations == before;
    return (no_allocation && seen == 42 && !task) ? 0 : 1;
}
```

Design notes:

- The capacity is part of the type. Pick it from the largest callback the code stores, and let the
  `static_assert` reject anything larger. The size of a lambda that captures by reference is
  unspecified by the standard; check it with `sizeof` on each compiler the code builds with.
- `std::launder` is required: the pointer to the byte buffer is not a pointer to the object created
  in it.
- Requiring a non-throwing move makes the wrapper's own move `noexcept`, which containers need to move
  instead of copy on growth (`std::vector` moves elements only when the move cannot throw or the type
  cannot be copied).
- `std::construct_at` and `std::destroy_at` (C++20; placement `new` and an explicit destructor call
  before that) are the low-level parts of a container; keep them in this one class, behind a tested
  interface, and not in application code (`.claude/brainiac/cpp.md`, foundation 1). MSVC 19.51
  rejected the explicit destructor call `source->~F()` for a closure type `F` (error C2300);
  `std::destroy_at` compiles on all three.

## 4. The standard wrappers

| Wrapper | Standard | Owns | Copyable | Signature can carry `const`, `&`, `&&`, `noexcept` | Empty call | Support on 2026-11-30 |
|---|---|---|---|---|---|---|
| `std::function` | C++11 | yes | yes | no; `operator()` is `const` but calls the target as non-`const` | throws `std::bad_function_call` | all |
| `std::move_only_function` | C++23 | yes | no | yes | undefined behaviour | libstdc++ 12 and later, MSVC 19.32 and later; **not in libc++ 23.1** |
| `std::copyable_function` | C++26 draft | yes | yes | yes | undefined behaviour | libstdc++ 16 only |
| `std::function_ref` | C++26 draft | no | yes (trivially copyable) | `const` and `noexcept` | cannot be empty | libstdc++ 16 only; libc++ lists it for its next release (24); MSVC STL no |

Measured on Compiler Explorer, 2026-11-30 (`sizeof`, and a counting `operator new` around
construction from trivially copyable callables of 8 to 64 bytes, from lambdas capturing smart
pointers, and from a callable whose move constructor is not `noexcept`):

| Library | `sizeof(std::move_only_function<void()>)` | Stored in place | Notes |
|---|---|---|---|
| libstdc++ (GCC 16.2) | 40 | callables up to 24 bytes with a non-throwing move; a lambda capturing a `std::shared_ptr` or a `std::unique_ptr` was stored in place | an 8-byte callable whose move constructor may throw was allocated |
| Microsoft STL (MSVC 19.51) | 64 | callables up to 56 bytes with a non-throwing move; a lambda capturing a `std::shared_ptr` or a `std::unique_ptr` was stored in place | a 64-byte callable and an 8-byte callable whose move constructor may throw were allocated |
| libc++ (LLVM 23.1) | not available | | |

`std::copyable_function<void()>` is 40 bytes and `std::function_ref<void()>` 16 bytes in libstdc++ 16.
For the three owning wrappers the standard rules out `std::bad_alloc` only when the target is a
function pointer or a `std::reference_wrapper`; for other small callables it only recommends storing
them in place, and the draft notes that this is possible only for types with a non-throwing move
constructor, which matches the libstdc++ measurement above. Calling an empty `move_only_function` or
`copyable_function` violates its precondition (undefined behaviour), unlike `std::function`.

Notes on `std::function_ref` in the draft:

- It binds to a callable at run time (`function_ref<int(int)> f = lambda;`), or at compile time to a
  function or member function given as a constant. The compile-time form takes a
  `std::constant_wrapper` (`std::cw<&Book::top>`) since P3948R1; earlier drafts and libstdc++ before
  that change used `std::nontype<&Book::top>`. GCC 16.2's libstdc++ accepts `std::cw` and has no
  `std::nontype`. Code written against one spelling does not compile with the other; gate it on the
  library version and keep it out of interfaces until the standard is published.
- Its `operator()` is `const` and it never owns, so the lifetime rules of section 2 apply unchanged.

```cpp
// C++26
#include <functional>
#include <version>

#if defined(__cpp_lib_function_ref)
using Callback = std::function_ref<int(int) const>;
#else
// Fallback where the library has no function_ref: a template parameter keeps the call direct.
#endif

#if defined(__cpp_lib_function_ref)
int apply_twice(Callback f, int x) { return f(f(x)); }
#else
template <class F>
int apply_twice(const F& f, int x) {
    return f(f(x));
}
#endif

int main(int argc, char**) {
    const int step = argc + 2;  // 3 when run without arguments
    const auto add_step = [step](int v) { return v + step; };
    return apply_twice(add_step, 1) == 1 + 2 * step ? 0 : 1;
}
```

Built as C++26: with libstdc++ 16 (GCC 16.2) the `function_ref` branch is used; Clang 23.1 with the
libstdc++ 15 that Compiler Explorer pairs it with, Clang 23.1 with libc++ 23.1, and MSVC 19.51 take
the fallback.

## Sources

All retrieved 2026-11-30.

- https://en.cppreference.com/w/cpp/utility/functional/function (in-place storage guaranteed only for
  function pointers and `reference_wrapper`; `bad_function_call`),
  `utility/functional/move_only_function`, `utility/functional/copyable_function`,
  `utility/functional/function_ref`, `utility/launder`, `memory/new/operator_new` (replacement)
- https://en.cppreference.com/w/cpp/compiler_support/26 (`function_ref`: libstdc++ 16, libc++ 24;
  `copyable_function`: libstdc++ 16)
- https://eel.is/c++draft/func.wrap.ref (constructors taking `constant_wrapper`; trivially copyable),
  `func.wrap.move`, `func.wrap.copy`
- https://gcc.gnu.org/pipermail/libstdc++-cvs/2026q2/044583.html (libstdc++ implements P3948R1:
  `nontype` removed, `constant_wrapper` constructors added to `function_ref`)
- `.claude/skills/cpp-standards/references/cpp23.md` and `cpp26.md` (library support columns)
- Compiler Explorer, 2026-11-30: feature-test macro probes, `sizeof` and allocation counts quoted
  above, builds of every block
