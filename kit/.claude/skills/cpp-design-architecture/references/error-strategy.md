# Designing the error strategy

Choosing how failure travels is a design decision taken once per layer and hard to change later
(E.1, "Develop an error-handling strategy early in a design"). The kit's rules for code that
already has a strategy are in `.claude/rules/cpp/error-handling.md`; the baseline compares the
mechanisms in `.claude/skills/advanced-cpp-engineering/references/architecture-patterns.md`
("Error-handling strategy"). This file adds the design decisions: which mechanism per layer, how
to translate at boundaries, what each costs on a latency-critical path, and how `noexcept` shapes
performance.

## Contents

1. The mechanisms and what each costs
2. One strategy per layer, translated at the boundary
3. A library error domain with `std::error_code`
4. Failure on the hot path
5. `noexcept` is a design decision
6. Builds without exceptions
7. Review questions
8. Sources

## 1. The mechanisms and what each costs

| Mechanism | Use it for | Cost when nothing fails | Cost when it fails |
|---|---|---|---|
| exception | broken invariants, failed construction, failures several layers up from where they can be handled | with the table-based unwinding of the Itanium C++ ABI (GCC and Clang on Linux) no instructions run for the `try` itself; the tables add binary size, and every call to a function that is not `noexcept` is an edge the optimiser must respect | the exception object is allocated (`__cxa_allocate_exception` on Itanium targets, which a counting `operator new` does not see: `.claude/skills/cpp-memory-allocators/references/allocation-cost-and-detection.md`), then the unwinder walks the tables frame by frame; no upper bound that a latency budget can use |
| `std::expected<T, E>` (C++23) | expected, recoverable failures returned to the immediate caller | the result is one object holding either `T` or `E`, plus a flag; one branch per check | the same branch; nothing allocated unless `E` allocates |
| `std::error_code` (C++11) | error values that cross libraries and need a category (system errors, a library's own domain) | 16 bytes (`sizeof` on libstdc++ 16, libc++ 23 and MSVC 19.51, x86-64: an `int` and a category pointer); no allocation | none beyond the check; the message string is built only when asked for |
| `std::optional<T>` (C++17) | absence that is not an error ("not found") | `T` plus a flag | none |
| assertion, `std::terminate`, contract violation (C++26 draft) | a bug: a violated precondition or invariant | an assertion is a compare and branch where enabled | the program stops; nothing to handle |

The size of the result type is part of the cost, because results are returned in registers only when
small and trivially copyable
(`.claude/skills/cpp-computer-architecture/references/abi-and-calling-conventions.md`). Measured
with `sizeof` on GCC 16.2 (libstdc++), Clang 23.1 with libc++ and MSVC 19.51:

| Type | libstdc++ 16 | libc++ 23 | MSVC 19.51 |
|---|---|---|---|
| `std::expected<std::int64_t, std::uint8_t>` (a one-byte error enum) | 16 | 16 | 16 |
| `std::expected<std::int64_t, std::error_code>` | 24 | 24 | 24 |
| `std::expected<std::int64_t, std::string>` | 40 | 32 | 40 |

An error type that carries a `std::string` makes every result as large as a string, and building
the message allocates when it does not fit the small-string buffer. On a hot path the error is an
enumeration; the text is produced later, off the path, from the code.

## 2. One strategy per layer, translated at the boundary

A typical low-latency service:

| Layer | Strategy | Why |
|---|---|---|
| start-up, configuration, connection set-up | exceptions | rare, far from where they are handled, and a failure usually ends the start-up |
| per-message path (decode, book update, risk, order send) | error values: an enum, `std::expected` with a small `E`, or a status code; counters for rejects | predictable cost, no allocation, every failure visible at the call |
| adapters around third-party libraries | catch what the library throws, return the layer's error values inward | the core never sees a foreign exception type |
| C or plugin boundary | status codes only; every entry point catches everything | an exception must not cross a C boundary (`api-abi-boundaries.md`, section 5) |
| thread entry functions | catch everything at the top, report through a channel or `std::exception_ptr` | an exception leaving the function passed to `std::thread` calls `std::terminate` |

The translation happens in exactly one place per boundary, the adapter. Section 3 shows one.

## 3. A library error domain with `std::error_code`

`std::error_code` is the C++11 way to give a library its own error values that still compare with
standard ones and print a message, without exceptions and without allocation on the error path:

```cpp
// C++17
#include <cassert>
#include <stdexcept>
#include <string>
#include <system_error>
#include <type_traits>

namespace feed {

// The library's own error values. Zero must mean success for std::error_code.
enum class Errc { ok = 0, gap_detected = 1, bad_checksum = 2, session_closed = 3 };

class Category final : public std::error_category {
public:
    const char* name() const noexcept override { return "feed"; }
    std::string message(int v) const override {
        switch (static_cast<Errc>(v)) {
        case Errc::ok: return "success";
        case Errc::gap_detected: return "sequence gap detected";
        case Errc::bad_checksum: return "bad checksum";
        case Errc::session_closed: return "session closed";
        }
        return "unknown feed error";
    }
};

inline const std::error_category& category() noexcept {
    static const Category instance;  // one object: categories are compared by address
    return instance;
}

// Found by argument-dependent lookup when an Errc converts to std::error_code.
inline std::error_code make_error_code(Errc e) noexcept { return {static_cast<int>(e), category()}; }

}  // namespace feed

template <>
struct std::is_error_code_enum<feed::Errc> : std::true_type {};

namespace feed {

// Stands in for a third-party call that reports failure by throwing.
inline int vendor_read(int seq) {
    if (seq < 0) throw std::runtime_error("vendor: negative sequence");
    return seq + 1;
}

// The adapter is the boundary: exceptions from the vendor stop here and become error codes.
// Inside the core, every failure is a value the caller must look at.
[[nodiscard]] inline std::error_code read_next(int expected_seq, int& out) noexcept {
    try {
        const int seq = vendor_read(expected_seq);
        if (seq != expected_seq + 1) return Errc::gap_detected;
        out = seq;
        return {};
    } catch (const std::exception&) {
        return Errc::session_closed;
    }
}

}  // namespace feed

int main() {
    int seq = 0;
    std::error_code ec = feed::read_next(41, seq);
    assert(!ec && seq == 42);

    ec = feed::read_next(-5, seq);
    assert(ec == feed::Errc::session_closed);
    assert(ec.category().name() == std::string("feed"));
    assert(ec.message() == "session closed");
}
```

Design notes:

- **The category object is a function-local static.** Its initialisation is thread-safe and happens
  once (C++11); categories compare by address, so there must be exactly one. In a shared library,
  that object must live in the library, not in a header copied into every module.
- **`message()` allocates; `value()` and comparisons do not.** Keep `message()` for logs and
  diagnostics off the hot path.
- **`read_next` is `noexcept` and catches the vendor's exceptions**: the adapter is where the
  strategy changes, and the `noexcept` makes that a checked promise (an escaping exception would
  call `std::terminate` instead of leaking into the core).
- With C++23, the same domain fits `std::expected<int, std::error_code>` (24 bytes for an `int64_t`
  value, section 1); the monadic chaining of `std::expected` is in `functional-techniques.md`,
  section 2.

## 4. Failure on the hot path

- **Errors are data.** A reject reason is an enumeration value returned to the caller and counted
  (the risk check in `trading-system-examples.md`, section 3). Formatting text, logging and stack
  traces belong to a cold path that runs later or on another thread.
- **Put the failure handling out of line.** A separate function marked `[[gnu::cold]]` (GCC and
  Clang; the GCC manual says it is optimised for size and that paths leading to its calls are marked
  unlikely) or `__declspec(noinline)` on MSVC keeps the hot function's instructions together. The
  assembly in `low-latency-architecture.md`, section 4 shows GCC 16.2 and Clang 23.1 placing such a
  function in `.text.unlikely`.
- **Do not throw in normal flow on the hot path** (`.claude/rules/cpp/hot-path.md`); a throw allocates
  and its duration has no bound. A failure that is expected under load (a full queue, a rejected
  order, a stale quote) is a value.
- **Validate once at the boundary, then trust the type.** The feed handler checks lengths and fields
  when bytes enter; the code past it takes decoded, validated structs and does not check again
  (`.claude/rules/cpp/security.md`).

## 5. `noexcept` is a design decision

`noexcept` is a promise: if an exception reaches the outermost block of a `noexcept` function,
`std::terminate` is called (cppreference, noexcept specifier). Two consequences shape designs:

- **Containers move only what promises not to throw.** `std::vector` growth uses
  `std::move_if_noexcept`, so an element type whose move constructor is not `noexcept` is *copied*
  on every reallocation, to keep the strong exception guarantee:

```cpp
// C++17
#include <cstdio>
#include <string>
#include <type_traits>
#include <utility>
#include <vector>

static int g_copies = 0;

// A move constructor without noexcept: std::vector keeps the strong guarantee on growth
// by copying instead of moving (std::move_if_noexcept).
struct Risky {
    std::string symbol;
    explicit Risky(std::string s) : symbol(std::move(s)) {}
    Risky(const Risky& o) : symbol(o.symbol) { ++g_copies; }
    Risky(Risky&& o) : symbol(std::move(o.symbol)) {}  // may throw, as far as the type says
    Risky& operator=(const Risky&) = default;
    Risky& operator=(Risky&&) = default;
    ~Risky() = default;
};

struct Safe {
    std::string symbol;
    explicit Safe(std::string s) : symbol(std::move(s)) {}
    Safe(const Safe& o) : symbol(o.symbol) { ++g_copies; }
    Safe(Safe&& o) noexcept : symbol(std::move(o.symbol)) {}
    Safe& operator=(const Safe&) = default;
    Safe& operator=(Safe&&) noexcept = default;
    ~Safe() = default;
};

template <class T>
int copies_during_growth() {
    g_copies = 0;
    std::vector<T> v;  // no reserve: grows several times
    for (int i = 0; i < 100; ++i) v.emplace_back("SYM" + std::to_string(i));
    return g_copies;
}

int main() {
    static_assert(!std::is_nothrow_move_constructible_v<Risky>);
    static_assert(std::is_nothrow_move_constructible_v<Safe>);
    const int risky = copies_during_growth<Risky>();  // every reallocation copied every element
    const int safe = copies_during_growth<Safe>();    // every reallocation moved
    std::printf("copies during growth: Risky %d, Safe %d\n", risky, safe);
    return risky > 0 && safe == 0 ? 0 : 1;
}
```

  The rule of zero avoids the problem (defaulted moves of `noexcept`-movable members are
  `noexcept`); a hand-written move constructor must say `noexcept` (C.66, "Make move operations
  `noexcept`"). A `static_assert(std::is_nothrow_move_constructible_v<T>)` next to a type that lives
  in vectors keeps it true. MSVC's `std::list` and `std::map` move constructors are not `noexcept`
  in 19.51 (`.claude/skills/cpp-memory-allocators/references/allocation-cost-and-detection.md`), so a
  type holding one is copied on vector growth there.
- **Mark `noexcept` what cannot fail or must not** (E.12): destructors (implicitly), moves, `swap`,
  accessors, and functions on the hot path whose failure modes are all values. Do not mark a function
  that can throw just to make it look cheaper; the promise is then a `std::terminate` waiting for
  input.

## 6. Builds without exceptions

Some low-latency and embedded code bases build with `-fno-exceptions`. The design consequences
(the kit's rule file lists the coding rules):

- every operation that can fail returns a value, including construction (factory functions), and
  every result is checked (`[[nodiscard]]` on functions and on error types);
- standard-library functions that report failure only by throwing (`at`, `std::stoi`,
  `optional::value`, allocation failure in containers) call `abort()` in libstdc++ at the point where
  they would have thrown: pre-allocate and validate so that they cannot fail;
- third-party libraries must support the mode, or sit behind an adapter compiled with exceptions.

## 7. Review questions

- Is the strategy written down per layer, and does the code follow it? Is there exactly one
  translation point per boundary?
- On the hot path: can any call throw in normal operation? Does any error type allocate or carry a
  string?
- Is every function that returns an error `[[nodiscard]]`, and is every result checked?
- Does every thread entry function and every C entry point catch everything?
- Is every hand-written move constructor `noexcept`, with a `static_assert` where the type lives in
  a vector?

## 8. Sources

Checked on 2026-11-30:

- cppreference: `std::expected` (monadic operations, `__cpp_lib_expected` 202211L), `std::error_code`,
  `std::error_category`, the noexcept specifier (`std::terminate` on an escaping exception),
  `std::thread` constructor (an exception from the thread function calls `std::terminate`), storage
  duration (thread-safe initialisation of block-scope statics).
- GCC manual: the `cold` function attribute.
- C++ Core Guidelines: E.1, E.12, C.66.
- Sizes in section 1 measured on Compiler Explorer with GCC 16.2, Clang 23.1 with libc++, and MSVC
  19.51. Both examples were compiled with warnings as errors on GCC 16.2, Clang 23.1 (libstdc++ and
  libc++) and MSVC 19.51, and run, also under AddressSanitizer and UndefinedBehaviorSanitizer.
