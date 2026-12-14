# Input handling: parsers, sizes, format strings, paths, comparisons and secrets

Checked on 2026-11-27 (examples re-run and claims re-checked on 2026-11-30)
against the GCC 16.2 and Clang 23.1 manuals, cppreference, the C++ working
draft, the Linux man-pages 6.19, the glibc manual and NEWS, Microsoft Learn, and the OpenSSL and
libsodium documentation. The six programs compile without warnings on GCC 16.2, Clang 23.1
(libstdc++ 15 and libc++ 23) and MSVC 19.51 and run clean; results quoted as measured come from
those runs on Compiler Explorer. The rules themselves are in `.claude/rules/cpp/security.md`; this
file gives the forms that satisfy them and the reasons the obvious forms do not.

A trust boundary is any place where bytes arrive that this program did not produce: a socket, a
file, a pipe, shared memory written by another process, an environment variable, a command line,
the return of a C API. The code right behind it is where memory-safety defects become
vulnerabilities, because the attacker chooses the bytes.

## 1. Parsers

Rules for a decoder at a boundary:

1. **One cursor, one bounds check.** All reads go through a small reader type that owns the
   remaining range. No function in the parser sees a raw pointer and a separate length.
2. **Parse into a validated type, once.** Code past the parser takes the result type, not the
   bytes. A value that exists has been checked; nobody re-validates and nobody forgets to.
3. **Limits before use.** Every count, length and depth from the input is compared with a limit
   the program chose, before it sizes an allocation, a loop or a recursion.
4. **Decode field by field.** Do not overlay a struct on the buffer: that assumes alignment,
   padding, endianness and that every bit pattern is valid for every field.
5. **Reject what is not understood**: unknown versions, trailing bytes, values outside the
   domain. Lenient parsers end up with two readers that disagree about the same bytes.
6. **Fail as a value, and leave nothing half-filled.** Malformed input is expected; it is an
   error result, not an exception thrown through the I/O loop and not an `assert`
   (`.claude/rules/cpp/error-handling.md`).
7. **No allocation, no logging of the payload, bounded work.** The cost of rejecting a hostile
   message must not exceed the cost of accepting a good one.

<!-- test: gcc | -g -O1 -fsanitize=address,undefined -fno-sanitize-recover=all | exit 0 -->
<!-- test: clang | -g -O1 -fsanitize=address,undefined -fno-sanitize-recover=all | exit 0 -->
<!-- test: libcxx | -O2 -D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_FAST | exit 0 -->
```cpp
// C++20
// A decoder for a length-prefixed binary message that never reads past its input,
// never trusts a count, allocates nothing and rejects anything it does not fully understand.
#include <array>
#include <concepts>
#include <cstddef>
#include <cstdint>
#include <optional>
#include <span>
#include <string_view>
#include <vector>

// Cursor over untrusted bytes. Every read is bounds-checked in one place.
class Reader {
public:
    explicit Reader(std::span<const std::byte> input) noexcept : rest_(input) {}

    [[nodiscard]] std::size_t remaining() const noexcept { return rest_.size(); }

    // Exactly `count` bytes, or nothing is consumed.
    [[nodiscard]] std::optional<std::span<const std::byte>> take(std::size_t count) noexcept {
        if (count > rest_.size()) { return std::nullopt; }
        const auto head = rest_.first(count);
        rest_ = rest_.subspan(count);
        return head;
    }

    // Fixed-width little-endian integer, assembled byte by byte: no alignment or aliasing assumption.
    template <std::unsigned_integral T>
    [[nodiscard]] std::optional<T> take_le() noexcept {
        const auto raw = take(sizeof(T));
        if (!raw) { return std::nullopt; }
        std::uint64_t value = 0;
        for (std::size_t i = 0; i < sizeof(T); ++i) {
            value |= std::to_integer<std::uint64_t>((*raw)[i]) << (8 * i);
        }
        return static_cast<T>(value);
    }

private:
    std::span<const std::byte> rest_;
};

enum class ParseError { none, truncated, unsupported_version, bad_symbol, bad_quantity, too_many_legs, trailing_bytes };

struct Order {
    static constexpr std::size_t max_symbol = 8;
    static constexpr std::size_t max_legs = 8;
    static constexpr std::uint32_t max_quantity = 1'000'000;

    std::uint64_t id = 0;
    std::uint32_t quantity = 0;
    std::array<char, max_symbol> symbol{};
    std::uint8_t symbol_length = 0;
    std::array<std::uint32_t, max_legs> legs{};
    std::uint8_t leg_count = 0;

    [[nodiscard]] std::string_view symbol_view() const noexcept { return {symbol.data(), symbol_length}; }
};

struct ParseResult {
    ParseError error = ParseError::none;
    Order order{};
};

// Wire format, little-endian:
//   u16 version (1) | u64 id | u32 quantity | u8 symbol_length | symbol | u16 leg_count | leg_count * u32
[[nodiscard]] ParseResult parse_order(std::span<const std::byte> input) noexcept {
    Reader reader{input};
    ParseResult result;
    Order& order = result.order;
    const auto fail = [&result](ParseError error) {
        result.error = error;
        result.order = Order{};                       // no half-filled object leaves the parser
        return result;
    };

    const auto version = reader.take_le<std::uint16_t>();
    if (!version) { return fail(ParseError::truncated); }
    if (*version != 1) { return fail(ParseError::unsupported_version); }

    const auto id = reader.take_le<std::uint64_t>();
    const auto quantity = reader.take_le<std::uint32_t>();
    const auto symbol_length = reader.take_le<std::uint8_t>();
    if (!id || !quantity || !symbol_length) { return fail(ParseError::truncated); }
    if (*quantity == 0 || *quantity > Order::max_quantity) { return fail(ParseError::bad_quantity); }
    if (*symbol_length == 0 || *symbol_length > Order::max_symbol) { return fail(ParseError::bad_symbol); }

    const auto symbol = reader.take(*symbol_length);
    if (!symbol) { return fail(ParseError::truncated); }
    for (std::size_t i = 0; i < symbol->size(); ++i) {
        const char c = std::to_integer<char>((*symbol)[i]);
        const bool allowed = (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '.';
        if (!allowed) { return fail(ParseError::bad_symbol); }
        order.symbol[i] = c;
    }

    const auto leg_count = reader.take_le<std::uint16_t>();
    if (!leg_count) { return fail(ParseError::truncated); }
    if (*leg_count > Order::max_legs) { return fail(ParseError::too_many_legs); }     // the limit, before any use of the count
    for (std::size_t i = 0; i < *leg_count; ++i) {
        const auto leg = reader.take_le<std::uint32_t>();
        if (!leg) { return fail(ParseError::truncated); }
        order.legs[i] = *leg;
    }
    if (reader.remaining() != 0) { return fail(ParseError::trailing_bytes); }

    order.id = *id;
    order.quantity = *quantity;
    order.symbol_length = *symbol_length;
    order.leg_count = static_cast<std::uint8_t>(*leg_count);
    return result;
}

// --- test support ---------------------------------------------------------------------------

void put_le(std::vector<std::byte>& out, std::uint64_t value, std::size_t width) {
    for (std::size_t i = 0; i < width; ++i) { out.push_back(static_cast<std::byte>((value >> (8 * i)) & 0xFFU)); }
}

std::vector<std::byte> encode(std::string_view symbol, std::uint32_t quantity, std::uint16_t declared_legs,
                              std::size_t actual_legs) {
    std::vector<std::byte> out;
    put_le(out, 1, 2);
    put_le(out, 42, 8);
    put_le(out, quantity, 4);
    put_le(out, symbol.size(), 1);
    for (const char c : symbol) { out.push_back(static_cast<std::byte>(c)); }
    put_le(out, declared_legs, 2);
    for (std::size_t i = 0; i < actual_legs; ++i) { put_le(out, 100 + i, 4); }
    return out;
}

int main() {
    const auto good = encode("ES.Z6", 10, 2, 2);
    const ParseResult parsed = parse_order(good);
    if (parsed.error != ParseError::none || parsed.order.symbol_view() != "ES.Z6" || parsed.order.legs[1] != 101) { return 1; }

    // Every strict prefix of a valid message must be rejected as truncated.
    for (std::size_t length = 0; length < good.size(); ++length) {
        if (parse_order(std::span{good}.first(length)).error != ParseError::truncated) { return 2; }
    }
    if (parse_order(encode("ES.Z6", 10, 0xFFFF, 2)).error != ParseError::too_many_legs) { return 3; }
    if (parse_order(encode("es/z6", 10, 0, 0)).error != ParseError::bad_symbol) { return 4; }
    if (parse_order(encode("ES.Z6", 0, 0, 0)).error != ParseError::bad_quantity) { return 5; }
    if (parse_order(encode("ES.Z6", 10, 1, 2)).error != ParseError::trailing_bytes) { return 6; }
    return 0;
}
```

Notes on the design:

- `Reader::take` is the only place that compares a length with what remains, and it compares
  `count > rest_.size()`, never `offset + count > size`: there is no addition that can wrap.
- `take_le` builds the integer from bytes, so the code is the same on every byte order and never
  forms a misaligned or type-punned pointer. Compilers recognise the pattern; check the assembly
  if the decoder is hot (`.claude/skills/cpp-compilers-codegen/SKILL.md`).
- The symbol is copied into the `Order`. Returning a `std::string_view` into the receive buffer
  would be faster by one small copy and would tie the lifetime of every `Order` to a buffer that
  the I/O layer reuses: a temporal defect waiting for a refactoring.
- The loop over every strict prefix is the cheapest high-value test a parser can have. It is also
  the seed of the fuzz target: the target calls `parse_order` on the fuzzer's bytes and, on
  success, re-encodes and compares
  (`.claude/skills/cpp-debugging/references/fuzzing.md` has the mechanics).
- On the hot path this parser is a handful of compares that are never taken for valid input, and
  no allocation. Validation is not what makes decoders slow; allocation and copying are.

Text formats follow the same rules. For numbers use `std::from_chars` (C++17): it does not skip
white space, does not depend on the locale, does not allocate, and reports through its return
value both "no digits" (`std::errc::invalid_argument`) and "out of range"
(`std::errc::result_out_of_range`). Check that the returned pointer is the end of the field.
`atoi` returns 0 for garbage, and `strtol` needs `errno` and an end pointer that are easy to get
wrong.

## 2. Integer arithmetic on untrusted sizes

The four patterns and their checked forms:

| Pattern | Wrong | Right |
|---|---|---|
| product for a size | `count * sizeof(T)` | `count > limit / sizeof(T)` first, or a checked multiply |
| offset plus length against a size | `offset + length <= size` | `offset <= size && length <= size - offset` |
| difference of unsigned values | `size - header` | `size >= header` first |
| narrowing | `static_cast<std::uint16_t>(length)` | `std::in_range<std::uint16_t>(length)` first (C++20) |

Tools for the checked form:

- **`__builtin_add_overflow`, `__builtin_sub_overflow`, `__builtin_mul_overflow`** (GCC and
  Clang): compute as if with infinite precision, store the result converted to the type of the
  third argument, and return true when that conversion lost information. The three types may
  differ. They work in constant expressions (the example below relies on it), and
  the GCC manual says the compiler uses hardware instructions where possible, "like conditional
  jump on overflow after addition, conditional jump on carry".
- **`<stdckdint.h>`: `ckd_add`, `ckd_sub`, `ckd_mul`** (C23; C++26). In C++26 the header declares
  three function templates in the global namespace; there is no `std::ckd_add` and no
  `<cstdckdint>`. Measured: available with `-std=c++26` on GCC 16.2 (libstdc++ 16), on Clang 23.1
  with libstdc++ 15, and on Clang 23.1 with libc++ 23 (there also in C++23 mode); not on MSVC
  19.51. In a C++20 or C++23 code base use the builtins behind a function, as below.
- **`std::in_range`, `std::cmp_less` and the other `std::cmp_*` functions** (C++20, `<utility>`)
  compare integers of different signedness by value.
- **MSVC** has neither the builtins nor the header: the division test is the portable fallback.

```cpp
// C++20
// Checked arithmetic for sizes that input can influence: the result or nothing, never a wrapped value.
#include <concepts>
#include <cstddef>
#include <cstdint>
#include <limits>
#include <optional>
#include <utility>

template <std::unsigned_integral T>
[[nodiscard]] constexpr std::optional<T> checked_add(T a, T b) noexcept {
#if defined(__GNUC__)                                   // GCC and Clang
    T result{};
    if (__builtin_add_overflow(a, b, &result)) { return std::nullopt; }
    return result;
#else
    if (a > std::numeric_limits<T>::max() - b) { return std::nullopt; }
    return static_cast<T>(a + b);
#endif
}

template <std::unsigned_integral T>
[[nodiscard]] constexpr std::optional<T> checked_mul(T a, T b) noexcept {
#if defined(__GNUC__)
    T result{};
    if (__builtin_mul_overflow(a, b, &result)) { return std::nullopt; }
    return result;
#else
    if (b != 0 && a > std::numeric_limits<T>::max() / b) { return std::nullopt; }
    return static_cast<T>(a * b);
#endif
}

// A value of one integer type as another, or nothing when it does not fit (std::in_range, C++20).
template <std::integral To, std::integral From>
[[nodiscard]] constexpr std::optional<To> checked_cast(From value) noexcept {
    if (!std::in_range<To>(value)) { return std::nullopt; }
    return static_cast<To>(value);
}

// Bytes for a header followed by `count` elements, with an upper limit that the caller chooses.
[[nodiscard]] constexpr std::optional<std::size_t> frame_bytes(std::size_t header, std::size_t count,
                                                               std::size_t element, std::size_t limit) noexcept {
    const auto payload = checked_mul(count, element);
    if (!payload) { return std::nullopt; }
    const auto total = checked_add(header, *payload);
    if (!total || *total > limit) { return std::nullopt; }
    return total;
}

static_assert(frame_bytes(16, 4, 8, 4096) == std::size_t{48});
static_assert(!frame_bytes(16, std::numeric_limits<std::size_t>::max() / 8 + 1, 8, 4096));   // product wraps
static_assert(!frame_bytes(16, std::numeric_limits<std::size_t>::max() / 8, 8,
                           std::numeric_limits<std::size_t>::max()));                        // sum wraps
static_assert(!frame_bytes(16, 1024, 8, 4096));                                              // over the limit
static_assert(checked_cast<std::uint16_t>(65535) == std::uint16_t{65535});
static_assert(!checked_cast<std::uint16_t>(65536));
static_assert(!checked_cast<std::uint32_t>(-1));
static_assert(!checked_cast<std::int32_t>(std::uint32_t{0x80000000U}));

int main(int argc, char**) {
    const auto count = static_cast<std::uint32_t>(argc) + 0x10000000U;      // not a constant for the compiler
    const std::uint32_t wrapped = count * 16U;                             // well defined, and wrong: 16
    const auto checked = checked_mul(count, std::uint32_t{16});
    return (wrapped == 16U && !checked) ? 0 : 1;
}
```

### A check written after the arithmetic is not a check

<!-- test: gcc | -O0 | expect /after=0 before=0/ | exit 0 -->
<!-- test: gcc | -O2 | expect /after=1 before=0/ | exit 0 -->
<!-- test: clang | -O2 | expect /after=1 before=0/ | exit 0 -->
<!-- test: gcc | -O2 -fwrapv | expect /after=0 before=0/ | exit 0 -->
<!-- test: clang | -O2 -fsanitize=signed-integer-overflow -fno-sanitize-recover=all | expect /signed integer overflow/ | exit nonzero -->
```cpp
// C++20
// A check written after a signed addition is a check the optimiser may delete.
#include <climits>
#include <cstdio>

bool fits_checked_after(int length, int extra) {
    const int total = length + extra;        // undefined behaviour when it overflows
    return total >= length;                  // "cannot be false" for extra >= 0, so it is folded away
}

bool fits_checked_before(int length, int extra) {
    if (extra >= 0) { return length <= INT_MAX - extra; }
    return length >= INT_MIN - extra;
}

int main(int argc, char**) {
    const int length = INT_MAX - 1 + argc;   // INT_MAX when run without arguments
    const int extra = argc;                  // 1
    std::printf("after=%d before=%d\n", fits_checked_after(length, extra), fits_checked_before(length, extra));
    return 0;
}
```

Measured: at `-O0` both functions report that `INT_MAX + 1` does not fit. At `-O2`, GCC 16.2 and
Clang 23.1 print `after=1 before=0`: the check that follows the addition says the value fits.
Signed overflow is undefined behaviour, so `total >= length` with a non-negative `extra` is
"always true" and is folded. MSVC 19.51 at `/O2` printed `after=0`, which is not a guarantee.

- `-fwrapv` makes signed overflow wrap and the late check work again (measured). It is a
  diagnostic and a whole-program dialect change, not a fix
  (`.claude/skills/cpp-debugging/SKILL.md`).
- Unsigned arithmetic wraps by definition, so a late check on unsigned values is not deleted. It
  is still easy to write it wrongly, and it leaves a window in which the wrapped value exists.
  Check before, or use an operation that reports overflow.
- In production, Clang and GCC can trap instead of continuing:
  `-fsanitize=signed-integer-overflow -fsanitize-trap=signed-integer-overflow` needs no run-time
  library and ends the process at the overflow. It costs a flag test per signed operation that
  the compiler cannot prove safe; measure before using it on arithmetic-heavy paths.

## 3. Format strings

```cpp
// C++20
// Text from outside is an argument, never the format.
#include <cstdio>
#include <format>
#include <string>
#include <string_view>

std::string describe(std::string_view user_text) {
    return std::format("rejected order: {}", user_text);        // the format is a literal, checked at compile time
}

int main() {
    const std::string_view hostile = "{}{}{:>999999999}%n%s";
    if (describe(hostile) != "rejected order: {}{}{:>999999999}%n%s") { return 1; }
    std::printf("%s\n", describe(hostile).c_str());             // "%s" is the format; the text is data

    // The run-time path exists for translated message catalogues. Fed with input it at least fails cleanly:
    bool threw = false;
    try {
        const std::string unused = std::vformat(hostile, std::make_format_args());
    } catch (const std::format_error&) {
        threw = true;
    }
    return threw ? 0 : 2;
}
```

- **`std::format` (C++20) checks its format string at compile time.** A format string that is not
  a constant expression does not compile: `std::format(user_text)` is rejected by GCC 16.2,
  Clang 23.1 and MSVC 19.51 (measured; "call to consteval function ... is not a constant
  expression"). The defect that remains possible is `std::vformat(user_text, ...)`, the explicit
  run-time path; with a hostile string it throws `std::format_error` (measured) and does not
  touch memory it should not, but it is still input controlling formatting, width and therefore
  allocation size.
- **The `printf` family has no such protection.** `std::printf(user_text)` reads whatever
  arguments the conversions ask for, and `%n` writes. Measured: GCC 16.2 with `-Wall -Wextra`
  gives **no warning** for it; with `-Wformat=2 -Werror=format-security` it is an error ("format
  not a string literal and no format arguments"). Clang warns by default
  (`-Wformat-security`). MSVC 19.51 at `/W4` is silent. Add the two GCC options to the build.
- The same applies to every function with a format parameter, including a project's own logging
  functions. Declare them with `[[gnu::format(printf, m, n)]]` so the compiler checks the calls.

## 4. Paths

```cpp
// C++17
// Resolve a path named by input so that the result is provably below a base directory.
#include <algorithm>
#include <filesystem>
#include <optional>
#include <system_error>

namespace fs = std::filesystem;

[[nodiscard]] std::optional<fs::path> resolve_inside(const fs::path& base_directory, const fs::path& untrusted) {
    // An absolute right-hand side replaces the left-hand side in operator/, so refuse it first.
    if (untrusted.empty() || untrusted.is_absolute() || untrusted.has_root_name() || untrusted.has_root_directory()) {
        return std::nullopt;
    }
    std::error_code error;
    fs::path base = fs::canonical(base_directory, error);                   // must exist; symlinks resolved
    if (error) { return std::nullopt; }
    if (!base.has_filename()) { base = base.parent_path(); }                // drop a trailing separator
    const fs::path candidate = fs::weakly_canonical(base / untrusted, error);   // resolves "..", and symlinks of the existing part
    if (error) { return std::nullopt; }

    // Compare whole components. A string prefix test would accept /srv/data-old for /srv/data.
    const auto mismatch = std::mismatch(base.begin(), base.end(), candidate.begin(), candidate.end());
    if (mismatch.first != base.end()) { return std::nullopt; }
    return candidate;
}

int main() {
    std::error_code error;
    const fs::path base = fs::temp_directory_path(error);
    if (error) { return 0; }                                                // nowhere to test: not a failure of the function
    const fs::path resolved = fs::canonical(base, error);
    if (error || resolved.empty()) { return 0; }                            // a sandbox that denies access to it

    if (!resolve_inside(base, "reports/2026/q3.csv")) { return 1; }
    if (!resolve_inside(base, "reports/../q3.csv")) { return 2; }           // stays inside
    if (resolve_inside(base, "../outside.txt")) { return 3; }
    if (resolve_inside(base, "reports/../../outside.txt")) { return 4; }
    if (resolve_inside(base, base / "inside-but-absolute.txt")) { return 5; }   // absolute input is refused as such
    if (resolve_inside(base, "")) { return 6; }
    return 0;
}
```

What the function guards against, in order:

- `base / untrusted` **replaces** the base when the right-hand side is absolute; the result of
  `"/srv/data" / "/etc/passwd"` is `/etc/passwd`. Hence the refusal of rooted input first.
- `..` components are kept by `operator/`. `weakly_canonical` resolves them and the symbolic
  links of the part of the path that exists.
- A string prefix comparison accepts `/srv/data-old/x` for the base `/srv/data`. The comparison
  has to be by component.

What it does not guard against: **the file system can change between the check and the open.**
Another process that can write inside the base directory can replace a component with a symbolic
link after `resolve_inside` returned. Where the directory is writable by a less trusted party, do
the containment in the kernel instead: on Linux 5.6 and later, `openat2` with
`RESOLVE_BENEATH` (fail if any component leaves the directory given by `dirfd`) or
`RESOLVE_IN_ROOT`, and then work with the returned descriptor, not the name. Landlock
(`sandboxing-and-platform.md`) limits the damage of any path mistake for the whole process.

On Compiler Explorer's Windows sandbox `canonical` on the temporary directory is denied, so the
MSVC run of this example returns before the checks; the code is compiled there, not exercised.

## 5. Deserialisation

The parser rules apply; formats with more structure add four:

- **The schema decides the types, not the message.** A field in the input must never select a
  class to construct, a function to call or a size to trust without a table of allowed values.
- **Bound depth and total size.** Recursive formats need a depth limit; nested lengths must fit
  inside their parent's remaining length, not just inside the buffer.
- **A checksum is not authentication.** A CRC detects accidents. An attacker recomputes it. If
  the bytes cross a boundary the sender does not control, authenticate them with a MAC or an AEAD
  (`crypto-and-randomness.md`) before parsing, and parse only what verified.
- **Formats that are read in place still need a validation pass.** A library that hands out
  accessors over the raw buffer is only memory-safe after its verifier has walked the buffer;
  check the library's documentation for the call and its limits, and count its cost in the
  latency budget. Reading shared memory written by another process has one more problem: the
  writer can change the bytes after they were validated. Copy first, then validate the copy.

## 6. Comparing secrets

`memcmp`, `==` on strings and `std::equal` stop at the first difference. The time they take tells
an attacker how many leading bytes of a guess were right, and that is enough to recover a MAC or
a token byte by byte.

- Use the library's function: `CRYPTO_memcmp` in OpenSSL, whose documentation says it takes time
  dependent on the length "but independent of the contents" of the two regions;
  `sodium_memcmp` in libsodium, which documents that it is not a lexicographic comparator and not
  a general replacement for `memcmp`.
- Compare fixed-length values (MACs, hashes of tokens). The length itself is not hidden.
- Do not write the loop yourself. Nothing in the C++ standard stops a compiler from turning an
  accumulate-the-differences loop back into one with an early exit; the libraries pin the
  behaviour with implementation techniques and tests that a project cannot reasonably maintain.
- Passwords are not compared at all: they are verified against a password hash with the
  library's function (libsodium `crypto_pwhash_str_verify`, Argon2-based).

## 7. Secrets in memory

**Wiping.** A `memset` of a buffer that is not read afterwards is a dead store. Measured: GCC
16.2 and Clang 23.1 at `-O2` both remove `std::memset(key, 0, sizeof key)` at the end of a
function, and both keep a call to `explicit_bzero`.

| Function | Where | Notes |
|---|---|---|
| `explicit_bzero` | glibc 2.25 and later, some BSDs | "never optimized away by the compiler" (man page) |
| `memset_explicit` | C23; glibc 2.43 | not declared by glibc 2.39 (measured) |
| `SecureZeroMemory` | Windows | |
| `OPENSSL_cleanse` | OpenSSL | documented as not optimised out |
| `sodium_memzero` | libsodium | |

The man page is frank about the limits: the function does not erase copies of the secret that
live in registers or in spilled stack slots, and forcing a variable into memory in order to
erase it can expose it for a moment when it would otherwise have stayed in a register. Wiping
reduces the lifetime of secrets in memory; it does not prove absence.

**Where the secret lives.** Each of these keeps a copy the wipe does not reach:

- a `std::string` or `std::vector` that grew (the old block is freed, not cleared) or was copied;
- a small-string buffer inside an object that was moved from;
- a log line, an exception message, a core dump, a debugger session, swap.

So a secret gets its own type: fixed size, not copyable, wiped in the destructor, never
formatted. For long-lived key material the pages themselves can be protected:

<!-- test: gcc | -g -O1 -fsanitize=address,undefined -fno-sanitize-recover=all | expect /locked=/ | exit 0 -->
```cpp
// C++20
// Key material in its own locked pages: not swapped, not in core dumps, not inherited by fork,
// wiped before the pages go back to the kernel. Linux; the Windows branch wipes and draws only.
#include <cstddef>
#include <cstdio>
#include <optional>
#include <span>
#include <utility>

#if defined(__linux__)
#  include <cassert>
#  include <cerrno>
#  include <cstring>
#  include <sys/mman.h>
#  include <sys/random.h>
#  include <unistd.h>
#elif defined(_WIN32)
#  define WIN32_LEAN_AND_MEAN
#  include <windows.h>
#  include <bcrypt.h>
#  pragma comment(lib, "bcrypt.lib")
#endif

// Overwrites memory in a way the optimiser may not remove.
void wipe(std::span<std::byte> bytes) noexcept {
#if defined(__linux__)
    explicit_bzero(bytes.data(), bytes.size());              // glibc 2.25
#elif defined(_WIN32)
    SecureZeroMemory(bytes.data(), bytes.size());
#endif
}

// Fills the range from the operating system's generator. False means: do not continue.
[[nodiscard]] bool fill_random(std::span<std::byte> bytes) noexcept {
#if defined(__linux__)
    while (!bytes.empty()) {
        const ssize_t got = getrandom(bytes.data(), bytes.size(), 0);    // blocks only before the pool is initialised
        if (got < 0) {
            if (errno == EINTR) { continue; }
            return false;
        }
        bytes = bytes.subspan(static_cast<std::size_t>(got));           // a large request may return fewer bytes
    }
    return true;
#elif defined(_WIN32)
    return BCRYPT_SUCCESS(BCryptGenRandom(nullptr, reinterpret_cast<PUCHAR>(bytes.data()),
                                          static_cast<ULONG>(bytes.size()), BCRYPT_USE_SYSTEM_PREFERRED_RNG));
#endif
}

#if defined(__linux__)
class SecretPages {
public:
    struct Protection {
        bool locked = false;        // mlock: never written to swap
        bool undumpable = false;    // MADV_DONTDUMP: left out of core dumps
        bool wiped_on_fork = false; // MADV_WIPEONFORK: a child sees zeroes
    };

    [[nodiscard]] static std::optional<SecretPages> create(std::size_t size) noexcept {
        const long page_size = sysconf(_SC_PAGESIZE);                   // -1 on failure
        if (page_size <= 0) { return std::nullopt; }
        const auto page = static_cast<std::size_t>(page_size);
        if (size == 0 || size > 1024 * page) { return std::nullopt; }
        const std::size_t length = (size + page - 1) / page * page;
        void* const base = mmap(nullptr, length, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        if (base == MAP_FAILED) { return std::nullopt; }
        SecretPages pages{static_cast<std::byte*>(base), size, length};
        pages.protection_.locked = mlock(base, length) == 0;             // can fail: RLIMIT_MEMLOCK
        pages.protection_.undumpable = madvise(base, length, MADV_DONTDUMP) == 0;
        pages.protection_.wiped_on_fork = madvise(base, length, MADV_WIPEONFORK) == 0;
        return pages;
    }

    SecretPages(SecretPages&& other) noexcept
        : base_(std::exchange(other.base_, nullptr)), size_(other.size_), length_(other.length_),
          protection_(other.protection_) {}
    SecretPages(const SecretPages&) = delete;
    SecretPages& operator=(const SecretPages&) = delete;
    SecretPages& operator=(SecretPages&&) = delete;

    ~SecretPages() {
        if (base_ == nullptr) { return; }
        wipe({base_, length_});
        // munmap also drops the lock. munmap(2) lists EINVAL (a range this object did not map) and
        // ENOMEM (unmapping that splits a mapping); neither applies to the whole mapping, so a
        // failure is a bug a destructor cannot report: checked in debug builds, outside the assert.
        const int unmapped = munmap(base_, length_);
        assert(unmapped == 0);
        static_cast<void>(unmapped);
    }

    [[nodiscard]] std::span<std::byte> bytes() noexcept { return {base_, size_}; }
    [[nodiscard]] Protection protection() const noexcept { return protection_; }

private:
    SecretPages(std::byte* base, std::size_t size, std::size_t length) noexcept
        : base_(base), size_(size), length_(length) {}

    std::byte* base_;
    std::size_t size_;
    std::size_t length_;
    Protection protection_{};
};
#endif

int main() {
#if defined(__linux__)
    auto key = SecretPages::create(32);
    if (!key || !fill_random(key->bytes())) { return 1; }
    const auto state = key->protection();
    std::printf("locked=%d undumpable=%d wiped_on_fork=%d\n", state.locked, state.undumpable, state.wiped_on_fork);
    std::byte check{0};
    for (const std::byte b : key->bytes()) { check |= b; }
    return check != std::byte{0} ? 0 : 1;        // 32 zero bytes from the generator: 2^-256
#else
    std::byte key[32];
    if (!fill_random(key)) { return 1; }
    wipe(key);
    return 0;
#endif
}
```

Measured on Compiler Explorer (Linux, GCC and Clang): `locked=1 undumpable=1 wiped_on_fork=1`.

- `mlock` keeps the pages out of swap. It can fail: the limit is `RLIMIT_MEMLOCK` for an
  unprivileged process. The man page warns that suspend-to-disk writes all of RAM regardless.
  Locked pages are also never paged out, which is why latency-sensitive processes lock memory
  for a different reason (`.claude/skills/cpp-memory-allocators/SKILL.md`).
- `MADV_DONTDUMP` (Linux 3.4) leaves the range out of core dumps and takes precedence over
  `coredump_filter`. Cores and recordings contain every other secret in the process: treat them
  as secrets (`.claude/skills/cpp-debugging/SKILL.md`). `prctl(PR_SET_DUMPABLE, 0)` disables
  dumps for the whole process; such a process also cannot be attached with `PTRACE_ATTACH`.
- `MADV_WIPEONFORK` (Linux 4.14) gives a child zero-filled pages for the range, so a forked
  worker does not inherit keys or generator state.
- `memfd_secret` (Linux 5.14; enabled by default since 6.5) goes further: its man page describes
  memory "inaccessible to anybody else - kernel included", and adds that there is no complete
  guarantee. Not used in the example.
- libsodium packages the pattern: `sodium_malloc` places the allocation against a guard page,
  adds a canary, locks it and excludes it from core dumps where the platform allows;
  `sodium_mlock` and `sodium_munlock` (which wipes) cover an existing region. Prefer it to the
  code above when libsodium is already a dependency.
- On Windows the corresponding calls are `VirtualLock` (limited by the process's minimum working
  set) and `SecureZeroMemory`; the example's Windows branch only draws and wipes.

None of this is for the hot path: lock and allocate at start-up, keep the key in place, and pass
a `std::span<const std::byte, N>` to the code that uses it.

## Sources

- GCC 16.2 manual: "Built-in Functions to Perform Arithmetic with Overflow Checking",
  "Options to Request or Suppress Warnings" (`-Wformat=2`, `-Wformat-security`).
- C++ working draft, [stdckdint.h.syn]; cppreference: `ckd_add` (C23), `std::in_range`,
  `std::from_chars`, `std::format`, `std::filesystem::weakly_canonical`, `memset_explicit`.
- Linux man-pages 6.19: `explicit_bzero(3)`, `getrandom(2)`, `mlock(2)`, `madvise(2)`,
  `memfd_secret(2)`, `openat2(2)`, `PR_SET_DUMPABLE(2const)`.
- glibc manual, "Erasing Sensitive Data"; glibc NEWS for 2.25 and 2.43.
- Microsoft Learn: `SecureZeroMemory`, `BCryptGenRandom`, `VirtualLock`.
- OpenSSL documentation: `CRYPTO_memcmp(3)`, `OPENSSL_cleanse(3)`.
- libsodium documentation: "Helpers", "Secure memory", "The pwhash* API".
