# Controlling code generation from the source

What the language and the three compilers give you to steer the optimiser: branch and layout hints,
inlining control, promises about values and aliasing, devirtualisation, compile-time evaluation, and
vectorisation requests with the reports that say whether they worked. Checked on 2026-11-26 against the
GCC 16.2 manual, the Clang 23.1 documentation, Microsoft Learn and cppreference; every example was
compiled without warnings and run on GCC 16.2, Clang 23.1 (libstdc++ and libc++) and MSVC 19.51, and on
GCC and Clang again under ASan and UBSan, unless a note next to it says otherwise. The assembly and
report excerpts were produced on Compiler Explorer with the flags shown.

Two rules come before every technique here:

1. **A hint is a hypothesis.** Profile data beats hand-written hints: the GCC manual says of
   `__builtin_expect` that you should prefer real profile feedback because programmers are bad at
   predicting how their programs behave, and GCC ignores the `hot` and `cold` attributes when
   `-fprofile-use` supplies a profile. Use hints where no profile can cover the case (an error path
   that training never takes) and keep the measurement that justified each one.
2. **A promise is undefined behaviour when it is false.** `[[assume]]`, `std::unreachable`,
   `__restrict`, `[[gnu::pure]]` and `[[gnu::const]]` are not checked. A wrong promise does not make
   the code slower; it makes it wrong, in a way that changes with the compiler version.

## 1. Branch probability and code layout

| Tool | Standard / compiler | What it does |
|---|---|---|
| `[[likely]]`, `[[unlikely]]` | C++20 | on a statement or label: this path is more (less) likely than the alternatives |
| `__builtin_expect(expr, value)` | GCC, Clang | the same for an integer expression; GCC treats it as true with probability 90% by default (parameter `builtin-expect-probability`) |
| `__builtin_expect_with_probability(expr, value, p)` | GCC, Clang | states the probability |
| `__builtin_unpredictable(expr)` | Clang | the branch cannot be predicted by the hardware: prefer a conditional move or select |
| `[[gnu::cold]]` | GCC, Clang | function is unlikely to run: optimised for size, placed in a cold text subsection, and every path that leads to a call of it is treated as unlikely |
| `[[gnu::hot]]` | GCC, Clang | function is a hot spot: optimised more aggressively and grouped with other hot functions |

What a hint changes is **layout**, not the branch predictor: the likely path becomes the fall-through,
the unlikely path moves out of line (and, with function splitting, out of the hot part of the text),
and inlining and register allocation favour the likely side. The predictor in the CPU learns the branch
by itself after a few executions; a hint cannot make an unpredictable branch predictable.

```cpp
// C++20
#include <cstdint>
#include <cstdio>
#include <span>

#if defined(__GNUC__)  // GCC and Clang
#  define APP_COLD [[gnu::cold]]
#  define APP_NOINLINE [[gnu::noinline]]
#elif defined(_MSC_VER)
#  define APP_COLD
#  define APP_NOINLINE __declspec(noinline)
#else
#  define APP_COLD
#  define APP_NOINLINE
#endif

struct Stats {
    std::uint64_t accepted = 0;
    std::uint64_t rejected = 0;
};

// The rare path: out of line, placed with other cold code, optimised for size.
APP_COLD APP_NOINLINE void reject(Stats& stats, std::uint32_t length) {
    ++stats.rejected;
    std::fprintf(stderr, "rejected a message of %u bytes\n", static_cast<unsigned>(length));
}

// The common path stays a straight line: the branch to reject() is laid out as not taken.
inline void on_message(Stats& stats, std::uint32_t length, std::uint32_t limit) {
    if (length > limit) [[unlikely]] {
        reject(stats, length);
        return;
    }
    ++stats.accepted;
}

int main() {
    const std::uint32_t lengths[] = {64, 128, 9000, 256};
    Stats stats;
    for (const std::uint32_t length : std::span{lengths}) {
        on_message(stats, length, 1500);
    }
    return (stats.accepted == 3 && stats.rejected == 1) ? 0 : 1;
}
```

Rules:

- Put the hint on the **rare** side and move the rare work into a `cold`, non-inlined function. That
  keeps the hot function small, which matters more than the branch itself: the instruction cache and
  the inliner both work on size.
- Do not sprinkle `[[likely]]` on ordinary branches. A wrong hint pushes the real hot path out of
  line. If a profile is available (`references/lto-pgo-bolt.md`), remove the hints that it contradicts.
- The same hint on both sides of one `if` is contradictory: Clang 23.1 warns "conflicting attributes
  'likely' are ignored" (`-Wignored-attributes`); GCC 16.2 accepts it silently.
- Check the effect in the assembly (is the rare block after the `ret`, or in `.text.unlikely` /
  `.text.cold`?) and with `perf stat -e branches,branch-misses,L1-icache-load-misses` on the real
  workload. A layout change that does not move a counter or a percentile is noise.

## 2. Inlining control

Inlining is the optimisation that enables most others: constant propagation, dead-code removal and
vectorisation work across a call only after it is inlined. The optimiser's own heuristics are good at
`-O2`; override them only with evidence.

| Request | GCC, Clang | MSVC | Notes |
|---|---|---|---|
| always inline | `[[gnu::always_inline]] inline` | `__forceinline` | GCC: failure to inline is an error; an indirect call may still not be inlined. MSVC: warning C4714 when it cannot inline |
| never inline | `[[gnu::noinline]]` | `__declspec(noinline)` | use on cold paths and on functions you want to see in a profile |
| inline everything called from here | `[[gnu::flatten]]` | none | applies to the body of one function; recursion is not flattened |
| no interprocedural optimisation at all | `[[gnu::noipa]]` (GCC) | none | stronger than `noinline`: also blocks cloning and constant propagation into the function; useful for benchmarks |
| see what happened | `-fopt-info-inline` (GCC), `-Rpass=inline -Rpass-missed=inline` (Clang) | `/Ob` level, warning C4710/C4711 | remarks name caller, callee and the reason |

- `inline` the keyword is about the one-definition rule, not about inlining. The optimiser inlines
  functions that are not declared `inline` (`-finline-functions` is part of GCC's `-O2`) and declines
  ones that are.
- A function defined in another translation unit cannot be inlined without link-time optimisation.
  That boundary, not the missing keyword, is the usual reason a small function stays a call.
- `always_inline` on a large function called from many places grows the hot text. Measure code size
  (`size`, `bloaty`) as well as time.
- GCC: `-Winline` reports functions declared `inline` that were not inlined.

```cpp
// C++17
#include <cstddef>
#include <cstdint>

#if defined(__GNUC__)  // GCC and Clang
#  define APP_ALWAYS_INLINE [[gnu::always_inline]] inline
#  define APP_NOINLINE [[gnu::noinline]]
#  define APP_FLATTEN [[gnu::flatten]]
#  define APP_PURE [[gnu::pure]]
#  define APP_CONST [[gnu::const]]
#elif defined(_MSC_VER)
#  define APP_ALWAYS_INLINE __forceinline
#  define APP_NOINLINE __declspec(noinline)
#  define APP_FLATTEN
#  define APP_PURE
#  define APP_CONST
#else
#  define APP_ALWAYS_INLINE inline
#  define APP_NOINLINE
#  define APP_FLATTEN
#  define APP_PURE
#  define APP_CONST
#endif

// const: the result depends on the argument values only; no memory is read. Two calls with the
// same argument may be folded into one.
APP_CONST APP_NOINLINE std::uint32_t bucket_of(std::uint32_t key) {
    return (key * 2654435761U) >> 28U;
}

// pure: no side effects, but may read memory. Calls may be folded while that memory is unchanged.
APP_PURE APP_NOINLINE std::size_t count_set(const std::uint8_t* flags, std::size_t size) {
    std::size_t total = 0;
    for (std::size_t i = 0; i < size; ++i) {
        total += flags[i] != 0 ? 1U : 0U;
    }
    return total;
}

APP_ALWAYS_INLINE std::uint32_t mix(std::uint32_t value) {
    return value ^ (value >> 15U);
}

// flatten: every call inside this function is inlined where possible (GCC, Clang).
APP_FLATTEN std::uint32_t checksum(const std::uint8_t* flags, std::size_t size) {
    std::uint32_t result = 0;
    for (std::size_t i = 0; i < size; ++i) {
        result = mix(result + flags[i]);
    }
    return result;
}

int main() {
    const std::uint8_t flags[8] = {1, 0, 1, 1, 0, 0, 1, 0};
    // The optimiser may call bucket_of and count_set once each here.
    const std::uint32_t buckets = bucket_of(42) + bucket_of(42);
    const std::size_t set = count_set(flags, 8) + count_set(flags, 8);
    return (buckets == 2 * bucket_of(42) && set == 8 && checksum(flags, 8) != 0) ? 0 : 1;
}
```

Observed at `-O2` on GCC 16.2 and Clang 23.1: `main` contains one call to `count_set` (the second
is folded because the function is `pure` and nothing was written in between) and no call to
`bucket_of` (the function is `const`, so the comparison is decided without calling it).

`pure` and `const` are promises. A `const` function that reads a global, or a `pure` one that writes
a counter, is miscompiled silently. GCC can propose candidates: `-Wsuggest-attribute=pure`,
`-Wsuggest-attribute=const`. Inside one translation unit, or with LTO, the optimiser derives the same
facts by itself (`-fipa-pure-const`, enabled at `-O1`), so the attributes pay off on declarations whose
definitions the optimiser cannot see.

## 3. Promises about values: `[[assume]]`, `std::unreachable`, alignment

| Tool | Standard / compiler | Meaning |
|---|---|---|
| `[[assume(expr)]];` | C++23; GCC 13, Clang 19, accepted by MSVC 19.51 | `expr` is not evaluated; behaviour is undefined if it would be false |
| `[[gnu::assume(expr)]];` | GCC 13+ in any language mode | the same, usable below C++23 |
| `__builtin_assume(expr)` | Clang | the same |
| `__assume(expr)` | MSVC | the same; `__assume(0)` marks unreachable code |
| `std::unreachable()` | C++23, `<utility>` | undefined behaviour if reached |
| `__builtin_unreachable()` | GCC, Clang | the same in any mode |
| `std::assume_aligned<N>(p)` | C++20, `<memory>` | returns `p`; the optimiser may assume it is aligned to `N` |
| `__builtin_assume_aligned(p, N)` | GCC, Clang | the same in any mode |

```cpp
// C++23
#include <cstddef>
#include <cstdint>
#include <utility>

enum class Side : std::uint8_t { buy, sell };

// Every enumerator is handled; std::unreachable() tells the optimiser that no other value arrives.
// Reaching it is undefined behaviour, so the claim must be enforced where the value is created.
constexpr int sign(Side side) {
    switch (side) {
    case Side::buy:
        return 1;
    case Side::sell:
        return -1;
    }
    std::unreachable();
}

// [[assume]]: the expression is not evaluated; if it would be false, behaviour is undefined.
// Here it lets the vectoriser drop the scalar loop for a remainder that cannot exist.
std::int64_t sum_blocks(const std::int32_t* values, std::size_t count) {
    [[assume(count % 8 == 0)]];
    std::int64_t total = 0;
    for (std::size_t i = 0; i < count; ++i) {
        total += values[i];
    }
    return total;
}

int main() {
    const std::int32_t values[16] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16};
    static_assert(sign(Side::sell) == -1);
    return (sum_blocks(values, 16) == 136 && sign(Side::buy) == 1) ? 0 : 1;
}
```

Measured on Compiler Explorer (instructions in `sum_blocks`, with the assumption / without):
GCC 16.2 `-O3` 43 / 49, GCC 16.2 `-O3 -march=x86-64-v3` 39 / 69, Clang 23.1 `-O2` 25 / 38. At GCC
`-O2` the count is the same (12): the loop is not vectorised there at all (section 6). On MSVC 19.51
`[[assume(x > 0)]]` and `__assume(x > 0)` in front of `x / 2` produced the same code as no assumption
in a test for this file; Microsoft's conformance table still lists the paper (P1774R8) as not
implemented, so do not count on an effect there.

Rules:

- Write an assumption only for a fact that code a few lines away already guarantees, and keep a
  checked build that verifies it: `assert(count % 8 == 0); [[assume(count % 8 == 0)]];` (the assert is
  active without `NDEBUG`). UBSan's `-fsanitize=unreachable` reports a reached
  `__builtin_unreachable`; no sanitizer checks a false `[[assume]]`.
- A value that comes from the wire, a file or another process is never assumed. Validate it, then the
  optimiser knows the range from the validation branch itself.
- An assumption with side effects (`[[assume(++n > 0)]]`) is legal and not evaluated; compilers may
  ignore it. Keep the expression simple: comparisons on locals are what the optimisers use.
- `std::unreachable()` after a `switch` over an `enum class` is safe only if no out-of-range value can
  be created; an enum read from a message must be range-checked first.

## 4. Aliasing: `__restrict` and the type-based rules

The compiler must assume that two pointers of compatible types may point into the same memory. For a
loop that reads through one pointer and writes through another, that forces a reload after every store
or a run-time overlap check before a vectorised version.

```cpp
// C++17
#include <cstddef>

// __restrict is accepted by GCC, Clang and MSVC (GCC and Clang also accept __restrict__).
// The promise: during the call, memory written through out is not read or written through a or b.
void add_scaled(float* __restrict out, const float* __restrict a, const float* __restrict b,
                float scale, std::size_t count) {
    for (std::size_t i = 0; i < count; ++i) {
        out[i] = a[i] + scale * b[i];
    }
}

// Without the promise the compiler must assume out may overlap a or b.
void add_scaled_may_alias(float* out, const float* a, const float* b, float scale, std::size_t count) {
    for (std::size_t i = 0; i < count; ++i) {
        out[i] = a[i] + scale * b[i];
    }
}

int main() {
    float a[64];
    float b[64];
    float out1[64];
    float out2[64];
    for (std::size_t i = 0; i < 64; ++i) {
        a[i] = static_cast<float>(i);
        b[i] = 2.0F;
    }
    add_scaled(out1, a, b, 0.5F, 64);
    add_scaled_may_alias(out2, a, b, 0.5F, 64);
    for (std::size_t i = 0; i < 64; ++i) {
        if (out1[i] != out2[i] || out1[i] != static_cast<float>(i) + 1.0F) {
            return 1;
        }
    }
    return 0;
}
```

What the three compilers reported for the two functions (Compiler Explorer, 2026-11-26):

| Compiler and flags | `add_scaled` | `add_scaled_may_alias` |
|---|---|---|
| GCC 16.2 `-O2 -fopt-info-vec-optimized -fopt-info-vec-missed` | "loop vectorized using 16 byte vectors" | "couldn't vectorize loop" (the `-O2` cost model does not add a run-time overlap check) |
| GCC 16.2 `-O3 -fopt-info-vec-optimized` | vectorized | vectorized, "loop versioned for vectorization because of possible aliasing" |
| Clang 23.1 `-O2 -Rpass=loop-vectorize` | "vectorized loop (vectorization width: 4, interleaved count: 2)" | the same remark (Clang adds the run-time check at `-O2`) |
| MSVC 19.51 `/O2 /Qvec-report:2` | "info C5001: loop vectorized" | "info C5001: loop vectorized" |

- `restrict` is C, not C++. `__restrict` is an extension on all three compilers; it is not part of a
  function's type and is not checked. Passing overlapping buffers is undefined behaviour.
- Prefer designs that need no promise: pass `std::span`s that the caller obtained from distinct
  objects and let LTO or inlining show the optimiser the provenance, or copy the scalar that the loop
  reloads into a local (`const float s = *scale_ptr;`) so that no store can change it.
- **Type-based aliasing** (`-fstrict-aliasing`, part of GCC's `-O2`; Clang's default except on MSVC
  and UEFI targets): the optimiser assumes an `int*` and a `float*` do not point to the same object.
  `char`, `unsigned char` and `std::byte` pointers may alias anything, which is why a loop that writes
  through `std::uint8_t*` often reloads its bounds and why a `char` buffer member next to a counter
  can block vectorisation. Reading one type's bytes as another is done with `std::memcpy` or
  `std::bit_cast` (C++20), which compile to the same single load.
- A `this` pointer is an alias like any other: a member function that stores through a pointer of the
  member's type must reload the member. Copy hot members to locals before a loop and store them back
  after it.

## 5. Devirtualisation

A virtual call costs an indirect branch (cheap when predicted) and, more important, blocks inlining.
The optimiser removes it when it can prove or guess the dynamic type.

```cpp
// C++17
#include <cstdint>

struct Pricer {
    virtual ~Pricer() = default;
    virtual std::int64_t price(std::int64_t quantity) const = 0;
};

struct FlatPricer final : Pricer {
    explicit FlatPricer(std::int64_t unit) : unit_{unit} {}
    std::int64_t price(std::int64_t quantity) const override { return unit_ * quantity; }

private:
    std::int64_t unit_;
};

// Static type is the base: an indirect call through the vtable, unless the optimiser can prove or
// guess the dynamic type.
std::int64_t total_dynamic(const Pricer& pricer, std::int64_t quantity) {
    return pricer.price(quantity);
}

// Static type is a final class: no other override can exist, so the call is direct and inlined.
std::int64_t total_final(const FlatPricer& pricer, std::int64_t quantity) {
    return pricer.price(quantity);
}

// The same without virtual dispatch at all: the type is a template parameter.
template <typename P>
std::int64_t total_static(const P& pricer, std::int64_t quantity) {
    return pricer.price(quantity);
}

int main() {
    const FlatPricer pricer{7};
    const bool ok = total_dynamic(pricer, 6) == 42 && total_final(pricer, 6) == 42 &&
                    total_static(pricer, 6) == 42;
    return ok ? 0 : 1;
}
```

Assembly at `-O2` (x86-64, Intel syntax, as printed by Compiler Explorer):

```text
GCC 16.2, total_dynamic: speculative devirtualisation
        mov     rax, QWORD PTR [rdi]              ; load the vtable pointer
        mov     rax, QWORD PTR [rax+16]           ; load the slot for price()
        cmp     rax, OFFSET FLAT:FlatPricer::price(long) const
        jne     .L10                              ; some other override: indirect jump
        mov     rax, QWORD PTR [rdi+8]            ; the guess was right: inlined body
        imul    rax, rsi
        ret
.L10:   jmp     rax

Clang 23.1, total_dynamic: plain indirect call
        mov     rax, qword ptr [rdi]
        jmp     qword ptr [rax + 16]

Both compilers, total_final: no vtable access
        mov     rax, QWORD PTR [rdi+8]
        imul    rax, rsi
        ret
```

How each mechanism is switched on:

| Mechanism | Where | Requirement |
|---|---|---|
| exact type known (object created in the same function, or after inlining) | all three | none: this is why inlining a factory removes virtual calls |
| `final` on the class or the member function | all three | the static type at the call must be the `final` class, or the function `final` in it |
| speculative ("if the slot is the one I expect, run the inlined body") | GCC `-fdevirtualize-speculatively` (`-O2`), from the type-inheritance graph of the translation unit; with a profile, GCC, Clang and MSVC promote the most frequent indirect-call target | none, or a profile |
| whole-program | GCC `-flto` (the linker plugin tells it which classes cannot be derived outside); Clang `-fwhole-program-vtables`, which requires `-flto` or `-flto=thin` and classes with hidden LTO visibility (`-fvisibility=hidden` or the linker option that asserts it); MSVC `/GL` + `/LTCG` | the optimiser must see every derived class |

- GCC names the candidates: `-Wsuggest-final-types` and `-Wsuggest-final-methods` (more effective
  with LTO).
- Where dispatch is per message or per order on a hot path, prefer static dispatch (a template
  parameter, `std::variant` with `std::visit`, or a `switch` on a tag) and keep `virtual` for the
  configuration-time boundary. See `.claude/skills/advanced-cpp-engineering/references/templates-and-compile-time.md`.
- Verify by looking for `call` or `jmp` through a register or memory operand in the hot function
  (`objdump -d --no-show-raw-insn app | grep -E 'call|jmp' | grep -E '\*|\['`) and with
  `perf stat -e branch-misses`; an indirect branch that mispredicts shows there, a predicted one does
  not.

## 6. Compile-time evaluation

| Keyword | Standard | Guarantee |
|---|---|---|
| `constexpr` variable | C++11 | initialised by a constant expression: no start-up code, eligible for read-only data |
| `constexpr` function | C++11, relaxed in C++14, C++20, C++23 | may be evaluated at compile time; **is** only where the context requires a constant (array bound, template argument, `constexpr`/`constinit` variable, `static_assert`) |
| `consteval` function | C++20 | every call is evaluated at compile time; no code is emitted for it |
| `constinit` variable | C++20 | static or thread storage is constant-initialised (ill-formed otherwise); the variable stays mutable |
| `if consteval` | C++23 | a branch taken only during constant evaluation |

```cpp
// C++20
#include <array>
#include <cstddef>
#include <cstdint>

// consteval: every call is evaluated by the compiler; no code for the function exists at run time.
consteval std::array<std::uint32_t, 256> make_crc32_table() {
    std::array<std::uint32_t, 256> table{};
    for (std::uint32_t i = 0; i < 256; ++i) {
        std::uint32_t value = i;
        for (int bit = 0; bit < 8; ++bit) {
            value = (value & 1U) != 0U ? (value >> 1U) ^ 0xEDB88320U : value >> 1U;
        }
        table[i] = value;
    }
    return table;
}

// constexpr variable: constant-initialised, placed in read-only data, no start-up code.
inline constexpr std::array<std::uint32_t, 256> crc32_table = make_crc32_table();

// constinit: constant-initialised but mutable; a compile error if the initialiser is not constant.
constinit std::uint64_t messages_seen = 0;

// constexpr function: runs in the compiler where a constant is required, otherwise at run time.
constexpr std::uint32_t crc32(const unsigned char* data, std::size_t size) {
    std::uint32_t crc = 0xFFFFFFFFU;
    for (std::size_t i = 0; i < size; ++i) {
        crc = crc32_table[(crc ^ data[i]) & 0xFFU] ^ (crc >> 8U);
    }
    return crc ^ 0xFFFFFFFFU;
}

constexpr unsigned char check_input[] = {0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39};
static_assert(crc32(check_input, sizeof check_input) == 0xCBF43926U);  // evaluated by the compiler

int main(int argc, char**) {
    unsigned char buffer[9];
    for (std::size_t i = 0; i < sizeof buffer; ++i) {
        buffer[i] = static_cast<unsigned char>(0x30 + argc + static_cast<int>(i));  // run-time data
    }
    ++messages_seen;
    return (crc32(buffer, sizeof buffer) == 0xCBF43926U && messages_seen == 1) ? 0 : 1;
}
```

Hot-path relevance:

- A table built by a `consteval` function costs nothing at start-up and cannot take part in the
  static-initialisation-order problem. A `static const` table filled by a function at run time costs
  a guard check on every access to a function-local static, or start-up time at namespace scope.
- `constexpr` on a function does not make a call with run-time arguments faster; it is the same code.
  Declaring a local `constexpr` (`constexpr auto mask = make_mask(7);`) is what forces evaluation.
- `thread_local` access through an initialisation wrapper costs a check on every use;
  a `constinit thread_local` needs none.
- The cost is compile time and, for big tables, object size. GCC and Clang limit constant evaluation
  (`-fconstexpr-ops-limit`, `-fconstexpr-loop-limit`, `-fconstexpr-depth` in GCC;
  `-fconstexpr-steps`, `-fconstexpr-depth` in Clang); raising a limit is a build-time decision.
- Check the result: the table should be in `.rodata` (`readelf -S`, `nm -C app | grep crc32_table`
  shows type `r` or `R`), and no `_GLOBAL__sub_I_` start-up function should mention it.

## 7. Vectorisation: requests and reports

The auto-vectoriser needs a countable loop, no loop-carried dependency it cannot rule out, no call
it cannot vectorise, and (for floating-point reductions) permission to reorder the additions. Which
optimisation level turns it on:

| Compiler | Loop vectoriser on at | Notes |
|---|---|---|
| GCC 16.2 | `-O2` with `-fvect-cost-model=very-cheap`; `-O3` with `dynamic` | at `-O2` a loop is vectorised only if the vector code replaces the scalar loop entirely: no run-time alias or alignment checks, no scalar remainder unless it is free |
| Clang 23.1 | whenever optimising at `-O2` or above | the loop and SLP vectorisers are enabled by default (`-fno-vectorize`, `-fno-slp-vectorize` turn them off); run-time overlap checks are added when needed |
| MSVC 19.51 | `/O2` | the auto-vectoriser is on by default at `/O2`; `/Qpar` adds the auto-paralleliser |

Reports:

| Compiler | Option | Output |
|---|---|---|
| GCC | `-fopt-info-vec-optimized`, `-fopt-info-vec-missed`, `-fopt-info-vec-all`; add `=file` to write to a file | one line per loop with source position: "loop vectorized using 32 byte vectors", "missed: couldn't vectorize loop" and the statement that stopped it |
| Clang | `-Rpass=loop-vectorize`, `-Rpass-missed=loop-vectorize`, `-Rpass-analysis=loop-vectorize` (the argument is a regular expression on pass names; `slp-vectorizer` for SLP) | remarks with width and interleave count, or the reason ("cannot prove it is safe to reorder floating-point operations", "loop control flow is not understood") |
| Clang | `-fsave-optimization-record` | a `.opt.yaml` file per object with every remark, for `opt-viewer` (`references/reading-compiler-output.md`) |
| MSVC | `/Qvec-report:1` (vectorised loops), `/Qvec-report:2` (also loops not vectorised, with a reason code) | "info C5001: loop vectorized", "info C5002: loop not vectorized due to reason '1203'"; the codes are listed under "Vectorizer and parallelizer messages" on Microsoft Learn |

Requests in the source:

```cpp
// C++17
#include <cstddef>

// OpenMP SIMD: a portable request to vectorise, including the reduction, which reorders the
// floating-point additions. Needs -fopenmp-simd (GCC, Clang) or /openmp:experimental (MSVC).
float sum_omp(const float* values, std::size_t count) {
    float total = 0.0F;
#if !defined(_MSC_VER)
#  pragma omp simd reduction(+ : total)
#endif
    for (std::size_t i = 0; i < count; ++i) {
        total += values[i];
    }
    return total;
}

// "No loop-carried dependencies": lets the vectoriser skip the overlap check between out and in.
void scale(float* out, const float* in, float factor, std::size_t count) {
#if defined(__clang__)
#  pragma clang loop vectorize(assume_safety)
#elif defined(__GNUC__)
#  pragma GCC ivdep
#elif defined(_MSC_VER)
#  pragma loop(ivdep)
#endif
    for (std::size_t i = 0; i < count; ++i) {
        out[i] = in[i] * factor;
    }
}

int main() {
    float in[32];
    float out[32];
    for (std::size_t i = 0; i < 32; ++i) {
        in[i] = 1.0F;
    }
    scale(out, in, 2.0F, 32);
    return (sum_omp(out, 32) == 64.0F) ? 0 : 1;
}
```

Compiled with `-fopenmp-simd` added on GCC and Clang. Two things found while compiling it:

- MSVC 19.51 with `/openmp:experimental` answers the `reduction` clause with warning C4849
  ("OpenMP 'reduction' clause ignored in 'simd' directive"), so the example leaves the pragma out
  there; a floating-point reduction is vectorised by MSVC under `/fp:fast` instead.
- Clang 23.1 under `-fsanitize=address` reports "loop not vectorized: the optimizer was unable to
  perform the requested transformation" (`-Wpass-failed`) for both pragmas: the instrumented loop
  cannot be vectorised. That is expected in a sanitizer build; the example is excluded from the
  Clang sanitizer run for this reason.

| Pragma | Compiler | Effect |
|---|---|---|
| `#pragma omp simd` with `reduction`, `simdlen`, `aligned`, `safelen` clauses | GCC and Clang with `-fopenmp-simd` (no OpenMP runtime is linked); MSVC with `/openmp:experimental` (subset) | the loop is to be vectorised; the programmer asserts it is safe |
| `#pragma GCC ivdep` | GCC | no loop-carried dependency prevents vectorisation |
| `#pragma GCC unroll n`, `#pragma GCC novector` | GCC | unroll factor; do not vectorise |
| `#pragma clang loop vectorize(enable \| disable \| assume_safety)`, `vectorize_width(n)`, `interleave_count(n)`, `unroll_count(n)`, `distribute(enable)` | Clang | hints per loop; `assume_safety` is the `ivdep` equivalent |
| `#pragma loop(ivdep)`, `#pragma loop(no_vector)`, `#pragma loop(hint_parallel(n))` | MSVC | ignore assumed dependencies; do not vectorise; parallelise (needs `/Qpar`) |

Rules:

- Read the report before changing the code. The usual blockers, in the order they are met: possible
  aliasing (fix with locals, `__restrict` or a pragma), a floating-point reduction (the additions may
  not be reordered without `-fassociative-math`, an `omp simd reduction` or `/fp:fast`), a call or a
  data-dependent exit in the loop body, a non-unit stride or indirect index, an induction variable
  narrower than the pointer (`unsigned i` with wrap-around semantics).
- A vectorised loop is not automatically faster: short trip counts pay for the set-up and the
  remainder. Measure with realistic sizes.
- Wider vectors need the instruction set (`-march`, `/arch`) and, for one binary on several CPUs,
  function multi-versioning: `references/optimization-flags.md`. Intrinsics and `std::simd` are a
  separate subject, covered in `.claude/skills/low-latency-hpc-engineering/references/simd-and-vectorization.md`.

## Sources

- GCC 16.2 manual (gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc): Common Attributes (`always_inline`,
  `assume`, `cold`, `const`, `flatten`, `hot`, `noinline`, `noipa`, `pure`, `target_clones`), Other
  Built-in Functions (`__builtin_expect`, `__builtin_expect_with_probability`,
  `__builtin_unreachable`, `__builtin_assume_aligned`), Loop-Specific Pragmas, Optimize Options
  (`-fdevirtualize`, `-fdevirtualize-speculatively`, `-fstrict-aliasing`, `-fvect-cost-model`,
  `-fipa-pure-const`), Warning Options (`-Wsuggest-final-types`, `-Wsuggest-attribute`), Restricted
  Pointers, Developer Options (`-fopt-info`).
- Clang 23.1 documentation (releases.llvm.org/23.1.0/tools/clang/docs): Users Manual (optimization
  reports, `-Rpass`, `-fsave-optimization-record`, strict aliasing defaults), Language Extensions
  (`__builtin_assume`, `__builtin_unpredictable`, `__builtin_expect_with_probability`, `#pragma clang
  loop`), Attribute Reference, Command Line Reference (`-fwhole-program-vtables`, `-fopenmp-simd`),
  LTO Visibility; LLVM "Auto-Vectorization in LLVM".
- Microsoft Learn: `__assume`, `__restrict`, `noinline`, inline functions (`__forceinline`),
  `#pragma loop`, `/Qvec-report`, "Vectorizer and parallelizer messages", "Auto-Parallelization and
  Auto-Vectorization", "Microsoft C/C++ language conformance" (P1774R8, P0627R6).
- cppreference: `attributes/likely`, `attributes/assume`, `utility/unreachable`,
  `memory/assume_aligned`, `language/constexpr`, `language/consteval`, `language/constinit`.
- C++ feature support per compiler: gcc.gnu.org/projects/cxx-status.html, clang.llvm.org/cxx_status.html.
