# C++26

**Draft, not a published standard. Status as of 2026-11-25, re-checked on 2026-11-30 with no change (isocpp.org and Herb Sutter's site have nothing newer than the trip report of 2026-11-21):** C++26 has no ISO publication yet. WG21 first completed the technical work in March 2026 (London Croydon) and the document went to its Draft International Standard (DIS) ballot. That first DIS ballot was not approved; according to Herb Sutter's trip report of 2026-11-21, five national bodies voted Disapprove because of contracts. At the Búzios meeting (16 to 21 November 2026) the committee answered the ballot comments, voted to keep contracts (111 in favour, 9 opposed, 8 abstaining), adopted four more papers for C++26, and completed the technical work a second time. A second DIS ballot is the "anticipated plan"; its dates and outcome are not known, and neither is the final ISO document number suffix. isocpp.org still names C++23 as the current standard and C++26 as in progress.

C++26 is a large release: compile-time reflection, contracts, `std::execution`, removal of undefined behaviour for uninitialized reads, a hardened standard library, and many smaller language and library additions. Select it with `-std=c++26` or `-std=c++2c` on GCC 14+ and Clang 17+ (both spellings were accepted by GCC 14.1 and Clang 17.0.1 and rejected by GCC 13.4 and Clang 16.0.0). GCC 16 additionally needs `-freflection` for reflection. MSVC has no C++26 switch: `/std:c++latest` enables whatever draft features exist, and compiler 19.51 ignores `/std:c++26` with warning D9002. In CMake use `set(CMAKE_CXX_STANDARD 26)`; the value `26` is known since CMake 3.25.

The four papers adopted in November 2026: P4451R2 (a label that makes one contract assertion always enforced, written `pre<std::contracts::controls::enforced>(x > 0)`), P4466R2 (using-declarators and reflection with modules), P4453R1 (memory allocation with senders and receivers), P3861R1 (more standard types usable as structural types). No compiler release is known to implement them yet. The public working draft at eel.is (generated 2026-08-23) predates them and already contains C++29 material, so it is not an exact picture of C++26.

Every row below is in the C++26 draft as of 2026-11-25 unless the row says otherwise. Released compilers on that date: GCC 16.2, Clang 23.1, MSVC 19.51 (Build Tools 14.51) and 19.52 (Build Tools 14.52). "17" for GCC and "24" for Clang mean development versions, not releases. In the MSVC column, "no (tested)" means compiler 19.51 with `/std:c++latest` rejected a test; "not listed" means no Microsoft document and no cppreference entry reports support.

## Language features

| Feature | What it gives you | Feature-test macro | GCC | Clang | MSVC |
|---|---|---|---|---|---|
| Static reflection: `^^`, splicers `[: :]`, `std::meta::info` | Inspect types, members and enumerators during translation and generate code from them | `__cpp_impl_reflection` 202603L | 16, only with `-freflection` | no | not listed |
| Expansion statements (`template for`) | A loop over a list of expressions, a range or a destructurable object, expanded during translation | `__cpp_expansion_statements` 202506L | 16 | 23 (partial) | not listed |
| Contracts: `pre`, `post`, `contract_assert` | Checked function preconditions, postconditions and in-body assertions | `__cpp_contracts` 202502L | 16 | no | no (tested) |
| Pack indexing | `Ts...[0]`, `args...[i]` | `__cpp_pack_indexing` 202311L | 15 | 19 | no (tested) |
| Placeholder variable `_` | A name that may be declared more than once in a scope when it is never used | `__cpp_placeholder_variables` 202306L | 14 | 18 | no (tested) |
| `= delete("reason")` | A message shown when a deleted function is selected | `__cpp_deleted_function` 202403L | 15 | 19 | no (tested) |
| User-generated `static_assert` messages | The message can be any constant expression that yields text | `__cpp_static_assert` 202306L | 14 | 17 | no (tested) |
| Structured binding as a condition | `if (auto [a, b] = f())` tests the whole object | `__cpp_structured_bindings` 202403L (202411L also covers packs in structured bindings) | 15 (tested: 14.2 rejects it) | 21 | no (tested) |
| Structured bindings can introduce a pack | `auto [first, ...rest] = t;` | `__cpp_structured_bindings` 202411L | 16 | 21 | not listed |
| Attributes for structured bindings | `auto [a, b [[maybe_unused]]] = p;` | `__cpp_structured_bindings` 202403L | 15 | 19 | not listed |
| `constexpr` cast from `void*` | Type erasure in constant evaluation | `__cpp_constexpr` 202306L | 14 | 17 | not listed |
| `constexpr` placement new | Construct objects in place during constant evaluation | `__cpp_constexpr` 202406L | 15 | 20 | not listed |
| Exceptions in constant evaluation | `throw` and `catch` inside constant expressions | `__cpp_constexpr_exceptions` 202411L | 16 | no | not listed |
| `constexpr` structured bindings | Bindings declared `constexpr` | none | 16 (no references to `constexpr` variables) | no (cppreference: 22, partial) | not listed |
| `constexpr` virtual inheritance | Classes with virtual bases in constant evaluation | `__cpp_constexpr_virtual_inheritance` 202506L | 16 | 24 | not listed |
| Erroneous behaviour for uninitialized reads; `[[indeterminate]]` | Reading an uninitialized automatic variable is no longer undefined; the attribute opts a variable out | none | 16 | no | not listed |
| `#embed` | Include a binary file as a list of integers | `__cpp_pp_embed` 202502L | 15 | 24 per Clang's status page (cppreference: 19); Clang 23.1 does not define the macro | not listed |
| Variadic friends | `friend Ts...;` | `__cpp_variadic_friend` 202403L | 15 | 20 | not listed |
| Trivial unions | Revised rules for the special members and member lifetime of unions (P3074R7, P3726R2) | `__cpp_trivial_union` 202603L | 17 | no | not listed |
| Concept and variable-template template parameters | Pass a concept or a variable template as a template argument | `__cpp_template_parameters` 202502L | no | no (cppreference: 22, partial) | not listed |
| Deprecation of `f(int...)` without a comma | Write `f(int, ...)`; the comma-less form is deprecated | none | 15 | 20 | not listed |
| No arithmetic between an enum and another enum or a floating-point value | The conversions deprecated in C++20 are removed | none | 14 | 18 | not listed |
| No comparison of two arrays | `a == b` on arrays is ill-formed | none | 15 | 20 | not listed |
| `delete` on a pointer to an incomplete class is ill-formed | A mistake that used to compile is now rejected | none | 15 | 19 | not listed |
| Returning a reference bound to a temporary is ill-formed | Catches a dangling reference during translation | none | 14 | 19 | not listed |
| Trivial relocation (`trivially_relocatable_if_eligible`, `std::trivially_relocate`) | **Not in C++26.** Adopted in February 2025 (P2786R13), removed again in November 2025 (P3920R0) | none | no | no | no |

MSVC 19.51 defines no C++26 language feature-test macro under `/std:c++latest` (macro probe on Compiler Explorer).

## Library features

"no" in the MSVC STL column means the feature does not appear in the STL changelog up to Build Tools 14.52; Microsoft states it has not started general work on C++26 library features.

| Feature | Header | What it gives you | Feature-test macro | libstdc++ | libc++ | MSVC STL |
|---|---|---|---|---|---|---|
| `std::execution` (senders and receivers) | `<execution>` | A common model for asynchronous and parallel work: schedulers, senders, receivers, algorithms | `__cpp_lib_senders` 202406L (202506L with later extensions) | no | no | no |
| `execution::task`, `counting_scope`, `parallel_scheduler` | `<execution>` | A coroutine task type, async scopes, a system thread-pool scheduler | `__cpp_lib_task`, `__cpp_lib_counting_scope`, `__cpp_lib_parallel_scheduler` 202506L | no | no | no |
| `std::inplace_vector` | `<inplace_vector>` | A vector with fixed capacity stored inside the object | `__cpp_lib_inplace_vector` 202406L (libstdc++ 16.2 reports 202603L) | 16 | no | no |
| `std::hive` | `<hive>` | A container where insertion may reuse the memory of erased elements and erasure does not relocate the others | `__cpp_lib_hive` 202502L | no | no | no |
| Linear algebra | `<linalg>` | BLAS-style free functions over `mdspan` | `__cpp_lib_linalg` 202311L | no | no | no |
| Data-parallel types | `<simd>` | `std::simd::vec` and masks for explicit SIMD code | `__cpp_lib_simd` 202411L | 16 (partial; 16.2 does not define the macro) | no | no |
| Hazard pointers | `<hazard_pointer>` | Safe memory reclamation for lock-free structures | `__cpp_lib_hazard_pointer` 202306L | no | no | no |
| Read-copy update | `<rcu>` | RCU domains and deferred reclamation | `__cpp_lib_rcu` 202306L | no | no | no |
| Debugging support | `<debugging>` | `std::breakpoint`, `std::is_debugger_present` | `__cpp_lib_debugging` 202311L (libstdc++ 16.2 reports 202403L) | 16 | 24 | no |
| `std::text_encoding` | `<text_encoding>` | Identify the literal and environment character encodings | `__cpp_lib_text_encoding` 202306L | 14 | 23 | no |
| `std::function_ref` | `<functional>` | Non-owning reference to a callable, for parameters | `__cpp_lib_function_ref` 202306L (libstdc++ 16.2 reports 202603L) | 16 | 24 | no |
| `std::copyable_function` | `<functional>` | Copyable counterpart of `move_only_function` | `__cpp_lib_copyable_function` 202306L | 16 | no | no |
| `std::optional<T&>` | `<optional>` | An optional that refers to an existing object instead of containing one | `__cpp_lib_optional` 202506L | 16 | 22 | no |
| `optional` as a range | `<optional>` | `begin()`/`end()`: iterate zero or one element | `__cpp_lib_optional_range_support` 202406L | 16 | 22 (marked experimental; 23.1 does not define the macro) | no |
| Saturation arithmetic | `<numeric>` | `saturating_add`, `saturating_sub`, `saturating_mul`, `saturating_div`, `saturating_cast` (named `add_sat`, ..., `saturate_cast` until March 2026) | `__cpp_lib_saturation_arithmetic` 202311L; 202603L with the new names | 14 (new names 16) | 18 (new names 23) | no |
| Contract-violation support | `<contracts>` | `std::contracts::contract_violation` and related enumerations for a violation handler | `__cpp_lib_contracts` 202502L | 16 | no | no |
| Reflection library | `<meta>` | `consteval` functions that query and build `std::meta::info` values | `__cpp_lib_reflection` 202603L | 16 (partial; needs `-freflection`) | no | no |
| `define_static_string`, `define_static_array`, `define_static_object` | `<meta>` | Turn translation-time data into objects with static storage | `__cpp_lib_define_static` 202506L | 16 | no | no |
| Hardened preconditions | many | In a hardened implementation, selected preconditions (such as index bounds) are checked and a violation terminates | `__cpp_lib_hardened_vector`, `__cpp_lib_hardened_span`, ... (202502L or 202506L) | 15 (partial per cppreference; 16.2 does not define `__cpp_lib_hardened_vector`) | not marked done on the status page | 19.44 and 19.50 (partial) |
| `std::format` changes | `<format>` | Type-checked width/precision arguments, pointer formatting, `std::dynamic_format` (was `runtime_format`) for strings not known during translation, `formatter` for `filesystem::path` | `__cpp_lib_format` up to 202603L; `__cpp_lib_format_path` 202403L | 16 reports 202603L | `runtime_format` 18, renamed 23; path formatter no | pointer formatting only (19.40) |
| `views::concat` | `<ranges>` | One view over several ranges in sequence | `__cpp_lib_ranges_concat` 202403L | 15 | 23 | no |
| More ranges: `views::indices`, `views::cache_latest`, `views::as_input`, `ranges::reserve_hint` | `<ranges>` | Index ranges, cached dereference, forced input-only view, size hints for `ranges::to` | `__cpp_lib_ranges_indices` 202506L, `__cpp_lib_ranges_cache_latest` 202411L, `__cpp_lib_ranges_as_input` 202502L, `__cpp_lib_ranges_reserve_hint` 202502L | 16, 15, 16, no | 22, no, no, no | no |
| `std::submdspan`, padded layouts, `aligned_accessor` | `<mdspan>` | Slices of an `mdspan`; layouts with padding; over-aligned access | `__cpp_lib_submdspan` 202306L (libstdc++ 16.2 reports 202603L), `__cpp_lib_aligned_accessor` 202411L | 16 | `aligned_accessor` 21; `submdspan` no | no |
| `std::indirect`, `std::polymorphic` | `<memory>` | Wrappers that own and manage the lifetime of an allocated object; `polymorphic` for class hierarchies | `__cpp_lib_indirect`, `__cpp_lib_polymorphic` 202502L | 16 | no | no |
| `std::is_within_lifetime` | `<type_traits>` | Ask during constant evaluation whether an object (for example a union member) is alive | `__cpp_lib_is_within_lifetime` 202306L | 17 | 22 | no |
| `subview()` on strings | `<string>`, `<string_view>` | A `string_view` of part of a string | `__cpp_lib_string_subview` 202506L | 16 | 22 | no |
| Freestanding additions | many | More of the library is required without an operating system (`optional`, `variant`, `string_view`, `array`, `expected`, `span`, `mdspan`, parts of `<algorithm>`, `<charconv>`, ...) | `__cpp_lib_freestanding_*` | 14 for several papers | no | 19.38 to 19.42 for several papers |

## Deprecated and removed

Removed from the language:

- Arithmetic conversions between an enumeration and a different enumeration or a floating-point type.
- Comparison of two operands of array type.
- `delete` on a pointer to an incomplete class type (now ill-formed).
- Binding a returned reference to a temporary (now ill-formed).
- `contract_assert` is a new keyword; keywords, identifiers with special meaning and attribute names (so also `pre` and `post`) can no longer be macro names; `T...[n]` in a parameter list now means pack indexing.
- The `[[carries_dependency]]` attribute (it is gone from the draft's table of `__has_cpp_attribute` values, [cpp.cond]; cppreference marks it removed in C++26).

Removed from the library:

- `<codecvt>`, `<strstream>`, `std::wstring_convert` and `std::wbuffer_convert`.
- The atomic access API for `shared_ptr` objects (use `std::atomic<std::shared_ptr<T>>`).
- `basic_string::reserve()` with no argument, and `allocator<T>::is_always_equal`.

Deprecated:

- Ellipsis parameters without a preceding comma: `void f(int...)`.
- `std::is_trivial` and `std::is_trivial_v` (and the notion of a trivial type).
- `std::memory_order::consume`; it now means the same as `acquire`.
- The free function `std::visit_format_arg` (a member `visit` replaces it).

Behaviour changes: `std::to_string` for floating-point values produces different text (`to_string(1e-7)` gives `"1e-07"`, not `"0.000000"`); calling `realloc` with a non-null pointer and size zero is erroneous behaviour.

## Use it well

- Treat every C++26 feature as subject to change until ISO publishes. The second DIS ballot is still ahead, and names moved as late as March 2026 (`add_sat` became `saturating_add`, `runtime_format` became `dynamic_format`). Code written against GCC 14's saturation functions already needs a branch on the macro value.
- Gate each use on its feature-test macro and compare the value, not only whether it is defined. Include `<version>` for library macros. Several macros were bumped for C++26 changes to an existing feature (`__cpp_lib_optional`, `__cpp_lib_format`, `__cpp_structured_bindings`).
- Keep C++26 constructs out of the public headers of a library that other toolchains must build. MSVC 19.51 accepts none of the C++26 language features tested here, and Clang 23 has neither contracts nor reflection.
- A missing macro is not always a missing compiler. GCC 16 defines `__cpp_impl_reflection` and `__cpp_lib_reflection` only when `-freflection` is given, so a build without the flag silently takes the fallback path.
- Erroneous behaviour does not make uninitialized reads correct. An uninitialized automatic variable now holds an "erroneous value" chosen by the implementation, reading it is well-defined, and the implementation is allowed and encouraged to diagnose it. It is still a bug; initialize the variable. Memory from `new` keeps indeterminate values, and so does a variable marked `[[indeterminate]]`, for which the old undefined behaviour remains.
- A contract assertion is evaluated with one of four semantics: ignore, observe, enforce, quick-enforce. Which one is implementation-defined and can differ between evaluations and translation units. With a checking semantic it is unspecified whether the predicate itself is evaluated, so a predicate must have no side effects the program depends on.
- Know what each semantic does on violation. Observe calls the violation handler and continues; enforce calls the handler and then terminates the program; quick-enforce terminates without calling the handler; ignore does nothing. During constant evaluation a violation under a terminating semantic makes the program ill-formed.
- The handler is the global function `handle_contract_violation(const std::contracts::contract_violation&)`. Whether a program may replace it is implementation-defined; test `__cpp_lib_replaceable_contract_violation_handler` before defining one.
- A by-value parameter named in a postcondition must be declared `const` on every declaration of the function. Otherwise the code does not compile.
- GCC 16.2 specifics for contracts, observed on Compiler Explorer: `-std=c++26` alone parses contracts and defines `__cpp_contracts`, but linking then fails with an undefined `handle_contract_violation` unless `-fcontracts` (or `-lstdc++exp`) is added. Choose the semantic with `-fcontract-evaluation-semantic=`.
- Reflection exists only during translation. The functions in `<meta>` are `consteval` and `std::meta::info` values cannot reach run time. To use a result at run time, convert it first: splice it, or store it with `std::define_static_array` or `std::define_static_string`.
- Library hardening is a property of the implementation and its build mode. In a hardened implementation a violated hardened precondition terminates; in a non-hardened one it stays undefined behaviour. Do not remove your own checks at trust boundaries because the standard mentions hardening.
- Before switching an existing code base to `-std=c++26`, search for what was removed: `<codecvt>`, `<strstream>`, `wstring_convert`, enum-with-enum arithmetic, array comparisons, and macros named `pre`, `post` or `contract_assert`.
- Where things stand on 2026-11-25 (feature-test macros probed again on 2026-11-30, no change): GCC 16 with libstdc++ has most of the language, including reflection and contracts, and many library parts, but no `std::execution`, `hive`, `<linalg>`, `<rcu>` or `<hazard_pointer>`. Clang 23 has the smaller language features. No library ships `std::execution`.

## Examples

All examples were compiled through Compiler Explorer on 2026-11-25 with `-std=c++26 -Wall -Wextra -Wpedantic -Werror` on GCC 16.2 and Clang 23.1 (with libstdc++ and with `-stdlib=libc++`). Every C++26 construct is behind its feature-test macro, so each file also builds where the feature is missing. "Accepted" means exit code 0 and empty diagnostics. On 2026-11-30 all five were compiled again at `-O2` on the same compilers and on MSVC 19.51 (`/std:c++latest`, which takes every fallback path), and run, on GCC and Clang also under AddressSanitizer and UndefinedBehaviorSanitizer: all pass, except that the contracts example links on GCC 16.2 only with `-fcontracts`, as stated next to it (with the flag it runs and prints `contracts: yes`). The reflection example also ran with `-freflection` on GCC 16.2 and printed `reflection: yes, blue`.

Pack indexing, `= delete("reason")`, computed `static_assert` message, placeholder `_`. Accepted by GCC 16.2 and Clang 23.1 (both libraries); all four features active on both.

```cpp
#include <cstdio>
#include <mutex>
#include <string_view>

#if defined(__cpp_pack_indexing) && __cpp_pack_indexing >= 202311L
template <class... Ts>
constexpr auto first_and_last(Ts... values) {
    using First = Ts...[0];                                  // index a type pack
    return static_cast<First>(values...[0] + values...[sizeof...(Ts) - 1]);
}
#endif

#if defined(__cpp_deleted_function) && __cpp_deleted_function >= 202403L
void set_ratio(double value);
void set_ratio(int) = delete("pass a double; an int here is almost always a unit mistake");
#else
void set_ratio(double value);
#endif
void set_ratio(double value) { std::printf("ratio %.2f\n", value); }

#if defined(__cpp_static_assert) && __cpp_static_assert >= 202306L
constexpr std::string_view size_note = "this code assumes int has at least 32 bits";
static_assert(sizeof(int) >= 4, size_note);                  // message is a constant expression
#endif

std::mutex gate;

int main() {
#if defined(__cpp_pack_indexing) && __cpp_pack_indexing >= 202311L
    static_assert(first_and_last(1, 20, 300) == 301);
    std::puts("pack indexing: yes");
#else
    std::puts("pack indexing: no");
#endif

#if defined(__cpp_placeholder_variables) && __cpp_placeholder_variables >= 202306L
    std::lock_guard _(gate);                                 // a name that is never used
    const auto [_, count] = std::pair{'x', 3};               // a second _ in the same scope is fine
    std::printf("placeholder: yes (%d)\n", count);
#else
    std::lock_guard keep(gate);
    std::puts("placeholder: no");
#endif

    set_ratio(0.5);
}
```

Structured binding pack and structured binding as a condition. Accepted by GCC 16.2 and Clang 23.1 (both libraries); feature active on both.

```cpp
#include <charconv>
#include <cstdio>
#include <string_view>
#include <system_error>
#include <tuple>

#if defined(__cpp_structured_bindings) && __cpp_structured_bindings >= 202411L
// A structured binding can introduce a pack.
template <class Tuple>
constexpr auto sum_of(const Tuple& t) {
    const auto& [... parts] = t;
    return (parts + ... + 0);
}

// A structured binding can be the condition: the test is made on the whole
// object, here through from_chars_result's conversion to bool.
int parse_or(std::string_view text, int fallback) {
    int value = 0;
    const char* const last = text.data() + text.size();
    if (auto [ptr, ec] = std::from_chars(text.data(), last, value)) {
        return ptr == last ? value : fallback;   // success, but reject trailing text
    }
    return fallback;
}
#endif

int main() {
#if defined(__cpp_structured_bindings) && __cpp_structured_bindings >= 202411L
    static_assert(sum_of(std::tuple{1, 2, 3}) == 6);
    std::printf("%d %d\n", parse_or("42", -1), parse_or("x", -1));
#else
    std::puts("structured binding packs are not available");
#endif
}
```

Saturation arithmetic across the rename, and `std::inplace_vector`. Accepted by GCC 16.2 and Clang 23.1 (both libraries). `inplace_vector` is active only with libstdc++ 16.2; libc++ 23.1 and Compiler Explorer's default libstdc++ for Clang take the fallback.

```cpp
#include <cstdint>
#include <cstdio>
#include <numeric>
#include <version>

#if defined(__cpp_lib_inplace_vector) && __cpp_lib_inplace_vector >= 202406L
#include <inplace_vector>
#endif

// The functions were renamed late in the C++26 cycle; the macro value tells the two apart.
constexpr std::uint8_t brighten(std::uint8_t channel, std::uint8_t amount) {
#if defined(__cpp_lib_saturation_arithmetic) && __cpp_lib_saturation_arithmetic >= 202603L
    return std::saturating_add(channel, amount);
#elif defined(__cpp_lib_saturation_arithmetic)
    return std::add_sat(channel, amount);
#else
    const unsigned sum = unsigned{channel} + unsigned{amount};
    return static_cast<std::uint8_t>(sum > 255u ? 255u : sum);
#endif
}

int main() {
    static_assert(brighten(200, 100) == 255);
    std::printf("%d\n", static_cast<int>(brighten(10, 20)));

#if defined(__cpp_lib_inplace_vector) && __cpp_lib_inplace_vector >= 202406L
    std::inplace_vector<int, 4> recent;          // capacity is part of the type; no heap
    for (int sample : {3, 1, 4, 1, 5}) {
        if (!recent.try_push_back(sample)) {     // empty result means no room
            std::puts("buffer full, sample dropped");
        }
    }
    std::printf("%zu stored\n", recent.size());
#else
    std::puts("std::inplace_vector is not available in this standard library");
#endif
}
```

Contracts. Accepted by GCC 16.2 (contracts active; add `-fcontracts` to link and run) and Clang 23.1 (both libraries, fallback path).

```cpp
#include <cstdio>

#if defined(__cpp_contracts) && __cpp_contracts >= 202502L
#define HAVE_CONTRACTS 1
#else
#define HAVE_CONTRACTS 0
#endif

#if HAVE_CONTRACTS
// Parameters named in a postcondition must be const, so the check sees the caller's values.
int checked_divide(const int dividend, const int divisor)
    pre(divisor != 0)
    post(result : result * divisor <= dividend)
{
    contract_assert(dividend >= 0);
    return dividend / divisor;
}
#else
int checked_divide(int dividend, int divisor) {
    return divisor != 0 ? dividend / divisor : 0;
}
#endif

int main() {
    std::printf("contracts: %s\n", HAVE_CONTRACTS ? "yes" : "no");
    std::printf("%d\n", checked_divide(84, 2));
}
```

Reflection: enumerator names without a hand-written table. Accepted by GCC 16.2 with and without `-freflection` (active only with the flag) and by Clang 23.1 (both libraries, fallback path).

```cpp
#include <cstdio>
#include <string_view>
#include <version>

#if defined(__cpp_impl_reflection) && defined(__cpp_lib_reflection) \
    && defined(__cpp_expansion_statements)
#include <meta>
#define HAVE_REFLECTION 1
#else
#define HAVE_REFLECTION 0
#endif

enum class Color { red, green, blue };

#if HAVE_REFLECTION
// The loop is expanded during translation; no table of names exists unless it is used.
template <class E>
constexpr std::string_view enum_name(E value) {
    template for (constexpr auto e : std::define_static_array(std::meta::enumerators_of(^^E))) {
        if (value == [:e:]) {
            return std::meta::identifier_of(e);
        }
    }
    return "<unknown>";
}
#else
constexpr std::string_view enum_name(Color value) {
    switch (value) {
        case Color::red:   return "red";
        case Color::green: return "green";
        case Color::blue:  return "blue";
    }
    return "<unknown>";
}
#endif

int main() {
    static_assert(enum_name(Color::green) == "green");
    const std::string_view name = enum_name(Color::blue);
    std::printf("reflection: %s, %.*s\n", HAVE_REFLECTION ? "yes" : "no",
                static_cast<int>(name.size()), name.data());
}
```

## Sources

All retrieved 2026-11-25.

- https://herbsutter.com/ and https://herbsutter.com/2026/11/21/c26-is-done-again-trip-report-november-2026-iso-c-standards-meeting-buzios-brazil/ (DIS ballot result, Búzios votes, papers adopted); March 2026 report at https://herbsutter.com/2026/03/29/c26-is-done-trip-report-march-2026-iso-c-standards-meeting-london-croydon-uk/
- https://isocpp.org/std/the-standard and https://isocpp.org/std/status
- https://en.cppreference.com/w/cpp/26, https://en.cppreference.com/w/cpp/compiler_support/26, https://en.cppreference.com/w/cpp/feature_test
- https://gcc.gnu.org/projects/cxx-status.html, https://gcc.gnu.org/gcc-16/changes.html, https://gcc.gnu.org/onlinedocs/gcc/C-Dialect-Options.html, https://gcc.gnu.org/onlinedocs/gcc/C_002b_002b-Dialect-Options.html
- https://clang.llvm.org/cxx_status.html, https://releases.llvm.org/17.0.1/tools/clang/docs/ReleaseNotes.html
- https://libcxx.llvm.org/Status/Cxx26.html (the path `Cxx2c.html` no longer exists)
- https://learn.microsoft.com/en-us/cpp/overview/visual-cpp-language-conformance?view=msvc-180, https://learn.microsoft.com/en-us/cpp/build/reference/std-specify-language-standard-version?view=msvc-180, https://learn.microsoft.com/en-us/cpp/overview/what-s-new-for-msvc?view=msvc-180, https://learn.microsoft.com/en-us/visualstudio/releases/2026/release-notes
- https://devblogs.microsoft.com/cppblog/c23-support-in-msvc-build-tools-14-51 (statement on C++26 library work), https://github.com/microsoft/STL/wiki/Changelog and https://github.com/microsoft/STL/wiki/VS-2022-Changelog
- https://cmake.org/cmake/help/latest/prop_tgt/CXX_STANDARD.html
- https://eel.is/c++draft/ (generated 2026-08-23): `cpp.predefined`, `version.syn`, `basic.contract.eval`, `basic.contract.handler`, `dcl.contract.func`, `support.contract`, `basic.indet`, `defns.erroneous`, `structure.specifications`, `diff.cpp23`, `depr`, `meta.syn`, `numeric.ops.overview`, and the header synopses
- https://www.open-std.org/jtc1/sc22/wg21/docs/papers/2026/p4052r0.html (saturation rename), https://www.open-std.org/jtc1/sc22/wg21/docs/papers/2026/p3953r3.html (`dynamic_format`)
- https://godbolt.org/api/compilers/c++ and https://godbolt.org/api/compiler/<id>/compile (flag acceptance, macro probes, example builds)
