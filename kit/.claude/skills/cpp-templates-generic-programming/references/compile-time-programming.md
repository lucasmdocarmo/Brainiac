# Compile-time programming: `constexpr` per standard, `consteval`, type lists, reflection

What can run in the compiler in each standard, how to keep one function usable both during constant
evaluation and on a hot path, how to compute with types without recursion, and what the C++26 draft's
reflection contains and where it works today. Checked on 2026-11-30 against cppreference (`constexpr`,
`consteval`, `if`, reflection, compiler support for C++26), the working draft at eel.is (`expr.const`,
`stmt.if`, `meta.syn`), the GCC C++ status page and manual, Herb Sutter's report of the June 2025
Sofia meeting, and the CRC RevEng catalogue. Every block was compiled with warnings as errors on
GCC 16.2, Clang 23.1 (libstdc++ and libc++) and MSVC 19.51, run on GCC and Clang, and run again under
ASan and UBSan, unless a note says otherwise. Assembly excerpts are from Compiler Explorer.

`constexpr`, `consteval` and `constinit` as code-generation tools (no start-up code, tables in
read-only data, the evaluation limits `-fconstexpr-ops-limit` and `-fconstexpr-steps`) are covered in
`.claude/skills/cpp-compilers-codegen/references/source-level-codegen.md`, section 6. The per-standard
feature tables with compiler versions are in `.claude/skills/cpp-standards/SKILL.md` and its
references. This file is about writing compile-time code.

## 1. What a `constexpr` function may do, by standard

| Standard | Added inside constant evaluation |
|---|---|
| C++11 | a function body of one `return` statement (plus `static_assert`, `using`, `typedef`); literal types only; a `constexpr` member function is implicitly `const` |
| C++14 | local variables, loops, `if`/`switch`, mutation of objects created during the evaluation; member functions are no longer implicitly `const` |
| C++17 | `constexpr` lambdas (implicitly, when they qualify); `if constexpr`, whose discarded branch is not instantiated inside a template |
| C++20 | virtual calls, `dynamic_cast` and `typeid`; `try`/`catch` blocks (no throwing); `new`/`delete` and therefore `std::vector` and `std::string`, as long as everything allocated is freed before the evaluation ends; changing the active member of a union; uninitialised locals (trivial default initialisation); `std::is_constant_evaluated()`; `consteval` functions and `constinit` variables |
| C++23 | `if consteval`; non-literal variables, labels and `goto` in a `constexpr` function as long as evaluation does not reach them; `static constexpr` locals; no requirement that a `constexpr` function be usable in a constant expression at all; `consteval` propagates to the `constexpr` function templates that call it (also applied to C++20 as a defect report) |
| C++26 draft | `static_cast` from `void*` (type erasure in constant evaluation); placement `new`; throwing and catching exceptions; `constexpr` structured bindings; classes with virtual bases |

Feature-test macros: `__cpp_constexpr` rises with each step (`201304L` for C++14, `201603L` lambdas,
`201907L` and `202002L` for C++20, `202110L`, `202207L` and `202211L` for C++23, `202306L` and `202406L` for the C++26
draft). On 2026-11-30 GCC 16.2 and Clang 23.1 report `202406L` in C++26 mode; MSVC 19.51 reports
`202002L` with `/std:c++latest` even for the C++23 rules it implements, so a guard on the macro
under-reports MSVC. `__cpp_if_consteval` (`202106L`) and `__cpp_consteval` are separate macros.

Rules:

- `constexpr` on a function is permission, not a request. A call with run-time arguments runs at run
  time and is the same code as without the keyword. Force evaluation by initialising a `constexpr` or
  `constinit` variable, by a template argument, or with `consteval`.
- `if constexpr (std::is_constant_evaluated())` is always true (the condition of `if constexpr` is
  itself constant-evaluated). Use `if consteval` (C++23) or a plain `if` with the function.
- A C++20 transient allocation cannot survive into the program: a `constexpr std::vector` variable
  that holds elements does not compile. Compute into a `std::vector` inside a `consteval` function and return a
  `std::array` (or, in the C++26 draft, use `std::define_static_array`).
- The cost is compile time, and every compiler limits it (`references/compile-cost-and-diagnostics.md`).

## 2. One function, two implementations: `if consteval` (C++23)

The first branch of `if consteval` runs only during constant evaluation; the `else` branch runs only
at run time and may call anything: intrinsics, inline assembly wrappers, functions that are not
`constexpr`. That lets a hot-path function use the processor's instruction at run time while the same
function still builds tables and checks values in `static_assert`.

```cpp
// C++23
#include <cstddef>
#include <cstdint>
#include <span>

#if defined(__SSE4_2__) || (defined(_MSC_VER) && defined(_M_X64))
#include <nmmintrin.h>
#define APP_HAVE_CRC32_INSTRUCTION 1
#else
#define APP_HAVE_CRC32_INSTRUCTION 0
#endif

constexpr std::uint32_t crc32c_update_portable(std::uint32_t crc, unsigned char byte) {
    crc ^= byte;
    for (int bit = 0; bit < 8; ++bit) {
        crc = (crc & 1U) != 0U ? (crc >> 1U) ^ 0x82F63B78U : crc >> 1U;
    }
    return crc;
}

// CRC-32C (Castagnoli): a bit loop during constant evaluation, the CRC32 instruction at run time
// when the build enables it (GCC and Clang with -msse4.2 or a -march that has it; MSVC on x64).
constexpr std::uint32_t crc32c(std::span<const unsigned char> bytes) {
    std::uint32_t crc = 0xFFFFFFFFU;
    if consteval {
        for (const unsigned char byte : bytes) {
            crc = crc32c_update_portable(crc, byte);
        }
    } else {
        for (const unsigned char byte : bytes) {
#if APP_HAVE_CRC32_INSTRUCTION
            crc = _mm_crc32_u8(crc, byte);  // not constexpr: allowed only in this branch
#else
            crc = crc32c_update_portable(crc, byte);
#endif
        }
    }
    return crc ^ 0xFFFFFFFFU;
}

constexpr unsigned char check_input[] = {'1', '2', '3', '4', '5', '6', '7', '8', '9'};
static_assert(crc32c(check_input) == 0xE3069283U);  // the catalogue's check value for CRC-32/ISCSI

std::uint32_t checksum(std::span<const unsigned char> bytes) { return crc32c(bytes); }

int main(int argc, char**) {
    unsigned char runtime_input[9];
    for (std::size_t i = 0; i < sizeof runtime_input; ++i) {
        runtime_input[i] = static_cast<unsigned char>('0' + argc + static_cast<int>(i));  // "123456789"
    }
    return checksum(runtime_input) == 0xE3069283U ? 0 : 1;  // both paths agree
}
```

Compiled with `-O2 -msse4.2`, the body of `checksum` is a sequence of `crc32 eax, BYTE PTR [...]`
instructions on GCC 16.2 and Clang 23.1 (Clang unrolls by eight); MSVC 19.51 `/O2` emits a `crc32`
loop. Without `-msse4.2` GCC and Clang take the portable branch. The `static_assert` and the run-time
check use the same input, so a build where the two branches disagreed would fail its own test: keep
such a test for every `if consteval` function, because nothing else checks that the branches compute
the same thing.

## 3. Computing with types

A **type list** is a pack held in a template: `template <class... Ts> struct type_list {};`. Before
C++11, lists were nested pairs (`Typelist<H, Typelist<…>>` in *Modern C++ Design*) and every operation
was a recursive template; with variadic templates, folds (C++17), `consteval` functions (C++20) and
pack indexing (C++26 draft), most operations need no recursion and a fixed number of instantiations.

```cpp
// C++20
#include <array>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <type_traits>
#include <utility>

template <class... Ts>
struct type_list {
    static constexpr std::size_t size = sizeof...(Ts);
};

// Position of T in the list, or the list's size when absent: one array, one loop, no recursion.
template <class T, class... Ts>
consteval std::size_t index_of(type_list<Ts...>) {
    constexpr std::array<bool, sizeof...(Ts)> matches{std::is_same_v<T, Ts>...};
    for (std::size_t i = 0; i < matches.size(); ++i) {
        if (matches[i]) {
            return i;
        }
    }
    return sizeof...(Ts);
}

struct NewOrder {
    std::uint64_t id;
    std::int64_t price;
};
struct CancelOrder {
    std::uint64_t id;
};
struct Trade {
    std::uint64_t id;
    std::int64_t price;
    std::uint32_t quantity;
};

using Messages = type_list<NewOrder, CancelOrder, Trade>;

// The wire identifier of each message type is its position in the list.
template <class T>
inline constexpr std::uint8_t message_id = static_cast<std::uint8_t>(index_of<T>(Messages{}));

static_assert(message_id<CancelOrder> == 1);
static_assert(index_of<int>(Messages{}) == Messages::size);

template <class T>
T decode(const unsigned char* payload) {
    static_assert(std::is_trivially_copyable_v<T>);
    T message;
    std::memcpy(&message, payload, sizeof message);
    return message;
}

// Run-time identifier to compile-time type: a fold over || generates one comparison per type and a
// direct, inlinable call to the handler's overload for that type.
template <class Handler, class... Ts>
bool dispatch(type_list<Ts...>, std::uint8_t id, const unsigned char* payload, Handler& handler) {
    return [&]<std::size_t... I>(std::index_sequence<I...>) {
        return ((id == I && (handler(decode<Ts>(payload)), true)) || ...);
    }(std::index_sequence_for<Ts...>{});
}

struct Book {
    std::int64_t last_price = 0;
    std::uint32_t orders = 0;
    void operator()(const NewOrder&) { ++orders; }
    void operator()(const CancelOrder&) { --orders; }
    void operator()(const Trade& t) { last_price = t.price; }
};

int main() {
    Book book;
    const Trade trade{7, 10'050, 100};
    unsigned char wire[sizeof(Trade)];
    std::memcpy(wire, &trade, sizeof trade);
    const bool known = dispatch(Messages{}, message_id<Trade>, wire, book);
    const bool unknown = dispatch(Messages{}, 9, wire, book);
    return (known && !unknown && book.last_price == 10'050) ? 0 : 1;
}
```

What this replaces and what it costs:

- No recursion means a fixed number of instantiations per list operation instead of one per element
  (`references/compile-cost-and-diagnostics.md`).
- `dispatch` turns a run-time identifier into a compile-time type without a table of function
  pointers. Each handler call is direct and can be inlined; whether the comparisons become a jump
  table or a compare chain is the compiler's choice, so read the assembly when it matters. A table of
  function pointers indexed by the identifier is the alternative with a fixed cost per message (one
  indirect call) and no inlining. `std::variant` and `std::visit` (`references/static-dispatch.md`,
  section 5) make the same choice inside the library.
- `std::memcpy` into a local is the defined way to read a trivially copyable object from a byte
  buffer; compilers turn it into plain loads.

### Memoisation: what the compiler computes once

- A class template specialisation and a variable template specialisation are entities: the first use
  instantiates them, and later uses in the same translation unit refer to
  the same entity. Metaprograms that reuse intermediate specialisations get them for the cost of a
  lookup.
- A call to a `constexpr` or `consteval` **function** has no such identity: the standard does not
  require the compiler to remember its result, and the same call in two places may be evaluated
  twice. To compute an expensive table once per translation unit, store it in a variable:
  `template <class T> inline constexpr auto table = make_table<T>();`.
- Nothing is shared between translation units: every translation unit that uses `table<Quote>`
  evaluates its initializer again. Keep heavy compile-time computations out of widely included headers.

## 4. Reflection (C++26 draft)

C++26 is a draft (`.claude/skills/cpp-standards/references/cpp26.md`). Its reflection consists of
seven papers adopted in June 2025:

| Paper | Gives |
|---|---|
| P2996R13 Reflection for C++26 | the reflection operator `^^` producing a `std::meta::info` value; splicers `[: r :]` that turn a reflection back into a type, expression or name; the `<meta>` library of `consteval` functions (`members_of`, `nonstatic_data_members_of`, `enumerators_of`, `identifier_of`, `type_of`, `substitute`, …) |
| P3394R4 Annotations for reflection | `[[=value]]` annotations on declarations that reflection can read |
| P3293R3 Splicing a base class subobject | base classes handled like data members |
| P3491R3 `define_static_{string,object,array}` | turn compile-time data (a `std::vector` of reflections, a string) into objects with static storage that run-time code can use |
| P1306R5 Expansion statements | `template for`: a loop body instantiated once per element of a pack, a tuple-like object or a constant range |
| P3096R12 Function parameter reflection | reflect a function's parameters |
| P3560R2 Error handling in reflection | the `<meta>` functions report errors by throwing during constant evaluation |

What it is not: there is no general code injection (no generating declarations from strings or token
sequences; the one generator is `std::meta::define_aggregate`, which completes a class with given
data members), and `std::meta::info` values exist only during translation: anything that must reach run
time is spliced into code or stored with `define_static_array` or `define_static_string`.

Support on 2026-11-30:

| Compiler | State |
|---|---|
| GCC 16.2 | reflection behind **`-freflection`** with `-std=c++26` (the manual says "Enable experimental C++26 Reflection"); with the flag it defines `__cpp_impl_reflection` and `__cpp_lib_reflection` as `202603L` and `__cpp_lib_define_static` as `202506L`. Without the flag the macros are absent. cppreference marks the `<meta>` library as partial in libstdc++ 16; GCC's status page lists `apply_result`, `is_applicable_type` and `is_nothrow_applicable_type` as missing in 16. `template for` (`__cpp_expansion_statements` `202506L`) works without the flag |
| Clang 23.1 | no reflection; expansion statements partial per Clang's status page (iterating expansion statements not yet supported) and `__cpp_expansion_statements` not defined. Compiler Explorer carries an experimental Clang branch for P2996 (`clang-p2996`, flag `-freflection-latest`), which is not a release |
| MSVC 19.51 | no reflection, no expansion statements (`/std:c++latest` probe) |
| EDG | Compiler Explorer has "EDG 7.0 (reflection)" and "EDG trunk (reflection)" builds; EDG is a front end used by tools, not a code generator for a shipped toolchain |

The hot-path use is code generation without macros: a field-by-field serialiser, a comparison or a
hash derived from the type's members, with the same machine code a hand-written version would get.

```cpp
// C++26
// GCC 16: build with -std=c++26 -freflection; other compilers take the fallback branch.
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <version>

#if defined(__cpp_impl_reflection) && defined(__cpp_lib_reflection) && defined(__cpp_expansion_statements)
#include <meta>
#define APP_HAVE_REFLECTION 1
#else
#define APP_HAVE_REFLECTION 0
#endif

struct Quote {
    std::uint64_t id;
    std::int64_t bid;
    std::int64_t ask;
    std::uint32_t size;
};

#if APP_HAVE_REFLECTION
// Every non-static data member, in declaration order, packed without padding. Adding a member to
// Quote changes the output with no other edit.
template <class T>
std::size_t pack(const T& value, unsigned char* out) {
    std::size_t offset = 0;
    template for (constexpr auto member : std::define_static_array(
                      std::meta::nonstatic_data_members_of(^^T, std::meta::access_context::unchecked()))) {
        std::memcpy(out + offset, &value.[:member:], sizeof(value.[:member:]));
        offset += sizeof(value.[:member:]);
    }
    return offset;
}
#else
// Without reflection the member list is written by hand and must be kept in step with the type.
template <class T>
std::size_t pack(const T& value, unsigned char* out) {
    std::size_t offset = 0;
    auto put = [&](const auto& field) {
        std::memcpy(out + offset, &field, sizeof field);
        offset += sizeof field;
    };
    put(value.id);
    put(value.bid);
    put(value.ask);
    put(value.size);
    return offset;
}
#endif

std::size_t pack_quote(const Quote& quote, unsigned char* out) { return pack(quote, out); }

int main() {
    unsigned char buffer[64];
    const Quote quote{1, 2, 3, 4};
    return pack_quote(quote, buffer) == 28 ? 0 : 1;
}
```

GCC 16.2 with `-std=c++26 -freflection -O2` compiles `pack_quote` to four load/store pairs and
`mov eax, 28`: the loop and the offsets are gone, as in the hand-written version. Built on GCC with and
without `-freflection`, on Clang 23.1 (both libraries) and MSVC 19.51 (fallback branch); the
reflection branch also compiled on Compiler Explorer's `clang-p2996` branch and EDG 7.0 (reflection).
`std::meta::access_context::unchecked()` disables access checking, so private members are listed
too; `access_context::current()` applies the access of the code where it is written.

Use it today only where the repository already builds as C++26 with GCC 16 and accepts an
experimental flag. Keep the fallback and a test that compares the two outputs; library functions in
`<meta>` were still being renamed and extended in 2026.

## Sources

All retrieved 2026-11-30.

- https://en.cppreference.com/w/cpp/language/constexpr, `language/consteval`, `language/if`
  (`if consteval`, `if constexpr`), `types/is_constant_evaluated`, `language/reflection`,
  https://en.cppreference.com/w/cpp/compiler_support/26 (reflection rows; `<meta>` partial in
  libstdc++ 16)
- https://eel.is/c++draft/expr.const, `stmt.if`, `meta.syn`, `stmt.expand`
- https://gcc.gnu.org/projects/cxx-status.html (P2996R13 "16 (requires `-freflection`)"; P1306R5 in
  16; missing `apply_result` and the `is_applicable_type` traits in 16),
  https://gcc.gnu.org/onlinedocs/gcc/C_002b_002b-Dialect-Options.html (`-freflection`)
- https://clang.llvm.org/cxx_status.html (P2996: no; P1306: Clang 23, partial)
- https://herbsutter.com/2025/06/21/trip-report-june-2025-iso-c-standards-meeting-sofia-bulgaria/
  (the seven reflection papers and their titles)
- https://reveng.sourceforge.io/crc-catalogue/17plus.htm (CRC-32/ISCSI: poly 0x1edc6f41, check
  0xe3069283)
- `.claude/skills/cpp-standards/references/cpp17.md`, `cpp20.md`, `cpp23.md`, `cpp26.md` (compiler
  versions per feature)
- Compiler Explorer, 2026-11-30: feature-test macro probes, the builds of every block, the assembly
  of `checksum` and `pack_quote`, and the `clang_bb_p2996` and `edg-7_0-reflection` builds
