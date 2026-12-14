# Wire protocols and codecs: FIX, FAST, SBE, ITCH and OUCH, MDP 3.0, Aeron, and decoding within the language rules

Checked on 2026-11-26 against the FIX Trading Community's site and GitHub repositories, Nasdaq's
published specifications (TotalView-ITCH 5.0, OUCH 5.0 updated October 2025, MoldUDP64 1.00,
SoupBinTCP), CME Group's client documentation for MDP 3.0, and the Aeron, SBE and QuickFIX
repositories. The two programs were compiled without warnings and run on GCC 16.2 and Clang 23.1, and
on 2026-11-30 also on MSVC 19.51 (`/W4 /WX /permissive-`, `/std:c++latest` for the C++23 one).

Venue specifications change and each venue's own document decides. The layouts quoted here are for
orientation and for the examples; build a production decoder from the venue's current
specification and certify it in the venue's test environment.

## 1. Decoding bytes within the language rules

Bytes that arrive from a socket are not C++ objects of the message type. Three things go wrong when
a decoder pretends they are:

- **No object of that type lives there.** `reinterpret_cast<const Header*>(buffer)` followed by a
  read is undefined behaviour: the access goes through a type that is not the dynamic type of
  anything at that address (the strict aliasing rule). Compilers do optimise on that assumption.
- **Alignment.** A message at an odd offset in a datagram puts a 64-bit field on an address that is
  not a multiple of 8. Dereferencing a misaligned pointer is undefined behaviour; x86 usually
  tolerates it, other targets and vectorised code do not, and UBSan reports it (`-fsanitize=alignment`).
- **Byte order and padding.** A struct with natural alignment has padding the wire does not have,
  and the wire's byte order is the protocol's, not the host's.

The tools that are correct:

| Tool | Standard | Use |
|---|---|---|
| `std::memcpy` into an object | all | the general way to turn bytes into a value. For small fixed sizes compilers emit a plain load, no call: check the assembly once |
| `std::bit_cast<To>(from)` | C++20 | the same for two trivially copyable types of equal size, and usable in constant expressions |
| `std::byteswap` | C++23 (`<bit>`) | reverses the bytes of an integer; before C++23 use `__builtin_bswap16/32/64` on GCC and Clang |
| `std::endian` | C++20 (`<bit>`) | `std::endian::native` compared with `big` or `little` decides whether to swap; the test is a compile-time constant |
| `std::start_lifetime_as` | C++23 | creates an object of an implicit-lifetime type in existing storage without copying. libstdc++ 16 and MSVC 19.51 have it, libc++ 23 does not (`.claude/skills/cpp-memory-allocators/references/writing-allocators.md`). It does not fix alignment or byte order |
| `#pragma pack` / `__attribute__((packed))` | extension | removes padding, but taking the address of or a reference to a packed member yields a misaligned pointer (GCC and Clang warn with `-Waddress-of-packed-member`). Usable with care; not needed with the pattern below |

**The pattern used here** avoids all three problems without an extension: declare the wire layout
as a struct whose members are only `char`, `std::byte` arrays and small wrapper types that hold a
byte array. Such a struct has alignment 1 and no padding, so its layout is the wire layout
(asserted with `static_assert`), a `memcpy` of the message into it is well defined, and each field
converts itself to host byte order when read.

```cpp
// C++23
// Fixed-layout binary decoding within the language rules: a wire struct made only of byte
// arrays (alignment 1, no padding), filled with memcpy, with byte order handled per field.
// The message is Nasdaq TotalView-ITCH 5.0 "Add Order - No MPID Attribution" (36 bytes, big-endian).
#include <algorithm>
#include <array>
#include <bit>
#include <concepts>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <optional>
#include <span>
#include <string_view>
#include <type_traits>

namespace {

// An unsigned integer as it appears on the wire. Its only member is a byte array, so the type
// has alignment 1 and can sit at any offset; value() converts to the host's byte order.
template <std::unsigned_integral T, std::endian Order>
class Wire {
public:
    [[nodiscard]] constexpr T value() const noexcept {
        const T raw = std::bit_cast<T>(bytes_);  // same size, both trivially copyable
        return Order == std::endian::native ? raw : std::byteswap(raw);
    }

    constexpr void set(T value) noexcept {
        bytes_ = std::bit_cast<std::array<std::byte, sizeof(T)>>(Order == std::endian::native ? value
                                                                                              : std::byteswap(value));
    }

private:
    std::array<std::byte, sizeof(T)> bytes_{};
};

template <std::unsigned_integral T>
using BigEndian = Wire<T, std::endian::big>;
template <std::unsigned_integral T>
using LittleEndian = Wire<T, std::endian::little>;

// A 48-bit big-endian field has no matching integer type: assemble it from the bytes.
[[nodiscard]] constexpr std::uint64_t big_endian_48(const std::array<std::byte, 6>& bytes) noexcept {
    std::uint64_t value = 0;
    for (const std::byte byte : bytes) value = (value << 8) | std::to_integer<std::uint64_t>(byte);
    return value;
}

struct AddOrderWire {
    char message_type;                         // offset 0: 'A'
    BigEndian<std::uint16_t> stock_locate;     // 1
    BigEndian<std::uint16_t> tracking_number;  // 3
    std::array<std::byte, 6> timestamp;        // 5: nanoseconds since midnight
    BigEndian<std::uint64_t> order_reference;  // 11
    char side;                                 // 19: 'B' or 'S'
    BigEndian<std::uint32_t> shares;           // 20
    std::array<char, 8> stock;                 // 24: left justified, padded with spaces
    BigEndian<std::uint32_t> price;            // 32: fixed point, 4 implied decimal places
};

// The layout is part of the protocol: a change that breaks it must not compile.
static_assert(std::is_trivially_copyable_v<AddOrderWire>);
static_assert(std::is_standard_layout_v<AddOrderWire>);
static_assert(alignof(AddOrderWire) == 1);
static_assert(sizeof(AddOrderWire) == 36);
static_assert(offsetof(AddOrderWire, order_reference) == 11);
static_assert(offsetof(AddOrderWire, shares) == 20);
static_assert(offsetof(AddOrderWire, price) == 32);

// The same technique for a little-endian protocol: the SBE message header used by many venues.
struct SbeHeaderWire {
    LittleEndian<std::uint16_t> block_length;
    LittleEndian<std::uint16_t> template_id;
    LittleEndian<std::uint16_t> schema_id;
    LittleEndian<std::uint16_t> version;
};
static_assert(sizeof(SbeHeaderWire) == 8 && alignof(SbeHeaderWire) == 1);

// Copies the bytes into a real object. For 36 bytes the copy is a few register moves, and the
// result may be read through its own type without any aliasing or alignment question.
template <typename Message>
    requires std::is_trivially_copyable_v<Message>
[[nodiscard]] std::optional<Message> read_message(std::span<const std::byte> bytes) noexcept {
    if (bytes.size() < sizeof(Message)) return std::nullopt;  // never trust the sender for the length
    Message message{};
    std::memcpy(&message, bytes.data(), sizeof message);
    return message;
}

[[nodiscard]] std::string_view trimmed(const std::array<char, 8>& field) noexcept {
    const std::string_view text(field.data(), field.size());
    const std::size_t end = text.find_last_not_of(' ');
    return end == std::string_view::npos ? std::string_view{} : text.substr(0, end + 1);
}

// Compile-time checks of the byte-order logic.
constexpr bool wire_round_trip() {
    BigEndian<std::uint32_t> big;
    big.set(0x01020304U);
    LittleEndian<std::uint16_t> little;
    little.set(0xBEEFU);
    return big.value() == 0x01020304U && little.value() == 0xBEEFU &&
           std::bit_cast<std::array<std::byte, 4>>(big)[0] == std::byte{0x01} &&
           std::bit_cast<std::array<std::byte, 2>>(little)[0] == std::byte{0xEF};
}
static_assert(wire_round_trip());
static_assert(big_endian_48({std::byte{0}, std::byte{0}, std::byte{0}, std::byte{0}, std::byte{1}, std::byte{2}}) == 258);

}  // namespace

int main() {
    // An Add Order as it would arrive: locate 7, tracking 2, 09:30:00.000000001, reference
    // 0x0102030405060708, buy 100 shares of MSFT at 412.3500.
    constexpr std::array<unsigned char, 36> sample{
        'A', 0x00, 0x07, 0x00, 0x02, 0x1F, 0x1A, 0xCE, 0xD9, 0xF0, 0x01,
        0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 'B',
        0x00, 0x00, 0x00, 0x64, 'M', 'S', 'F', 'T', ' ', ' ', ' ', ' ',
        0x00, 0x3E, 0xEB, 0x6C};
    // Offset 1 into a buffer: deliberately misaligned for every multi-byte field.
    std::array<std::byte, 37> datagram{};
    std::memcpy(datagram.data() + 1, sample.data(), sample.size());

    const std::optional<AddOrderWire> order = read_message<AddOrderWire>(std::span(datagram).subspan(1));
    if (!order || order->message_type != 'A') return 1;

    const std::uint64_t nanoseconds = big_endian_48(order->timestamp);
    const std::uint32_t price = order->price.value();
    std::printf("locate %u ref %llx %c %u %.*s @ %u.%04u at %llu ns\n", order->stock_locate.value(),
                static_cast<unsigned long long>(order->order_reference.value()), order->side, order->shares.value(),
                static_cast<int>(trimmed(order->stock).size()), trimmed(order->stock).data(), price / 10000,
                price % 10000, static_cast<unsigned long long>(nanoseconds));

    const bool truncated_rejected = !read_message<AddOrderWire>(std::span(datagram).first(20)).has_value();
    const bool ok = order->stock_locate.value() == 7 && order->tracking_number.value() == 2 &&
                    nanoseconds == 34'200'000'000'001ULL && order->order_reference.value() == 0x0102030405060708ULL &&
                    order->side == 'B' && order->shares.value() == 100 && trimmed(order->stock) == "MSFT" &&
                    price == 4'123'500 && truncated_rejected;
    return ok ? 0 : 1;
}
```

Notes on the example:

- The offsets and sizes are those of the Add Order message in the ITCH 5.0 specification: type
  (1), stock locate (2), tracking number (2), timestamp (6), order reference number (8), buy/sell
  indicator (1), shares (4), stock (8), price (4).
- **Prices stay integers.** ITCH prices are fixed point with a stated number of implied decimals
  (4 here). Converting to `double` on the hot path costs time and exactness; keep the integer and
  format only for display.
- **Copy or view?** `read_message` copies 36 bytes. For large messages or when only a few fields
  are needed, read fields straight from the span at their offsets with a `load` function built on
  `memcpy` (as in `references/udp-multicast-market-data.md`); that is what generated SBE decoders
  do. Either way, check the length first and treat every length and count field as untrusted.
- **Dispatch on the message type with a `switch`**, not a table of `std::function` or virtual
  handlers; the compiler can turn a dense `switch` into a jump table (check the assembly) and the
  handlers can be inlined.
- **Fuzz the decoder** (libFuzzer with ASan and UBSan). A decoder is the part of a trading system
  that is exposed to whatever the network delivers.

## 2. FIX

FIX (Financial Information eXchange) is maintained by the FIX Trading Community. Its structure, as
the community describes it, separates the business messages from session management and from the
encoding, so the same messages can be carried in different encodings and over different transports.

### Versions

- **FIX 4.2 and FIX 4.4** are the widely deployed legacy versions and, by the community's statement,
  the only legacy versions still supported. Session and application messages share one version,
  named in `BeginString (8)`: `FIX.4.2`, `FIX.4.4`.
- **FIX 5.0 (with SP1 and SP2) separated the session layer from the application layer.** The
  session layer became FIXT: `BeginString (8)` is `FIXT.1.1`, and the application version is given
  by `DefaultApplVerID (1137)` in the Logon and may be overridden per message with
  `ApplVerID (1128)`.
- **"FIX Latest"** is the current application specification: since 2009 the protocol has been
  extended through extension packs rather than new numbered versions, and the community recommends
  it for new work.
- The **tagvalue encoding** is ISO 3531-1 (an ISO standard since 2022) and the classic **session
  layer** is ISO 3531-2. Other encodings of the same messages are FIXML, SBE, JSON, Google Protocol
  Buffers and ASN.1; FIXP is the high-performance session layer and SOFH a framing header.

### Tag=value encoding

A message is a sequence of fields `tag=value` each terminated by the SOH character (0x01):

- `BeginString (8)` is always the first field, `BodyLength (9)` always the second, `MsgType (35)`
  the third, and `CheckSum (10)` always the last.
- **`BodyLength`** is the number of bytes from the byte after its own delimiter up to and including
  the delimiter before the `CheckSum` field.
- **`CheckSum`** is the sum of all bytes before the `CheckSum` field, modulo 256, written as
  exactly three digits.
- A **repeating group** is introduced by a count field (data type NumInGroup, "the number of
  entries in a repeating group") and its entries follow one after another. The same tag therefore
  occurs several times in one message and the order of fields carries structure: a parser must
  preserve order and must not store fields in a map keyed by tag alone.
- **Data fields** (for example `RawData (96)` with `RawDataLength (95)`) may contain SOH; the
  length field that precedes them says how many bytes to take. A parser that splits on SOH alone
  is wrong for those tags.

### Session layer

The session layer gives ordered, recoverable delivery over TCP: each side numbers its messages
(`MsgSeqNum (34)`), and after a reconnect the sequence numbers show what the other side missed.
The administrative messages are Logon (`35=A`), Heartbeat (`0`), TestRequest (`1`), ResendRequest
(`2`), Reject (`3`), SequenceReset (`4`) and Logout (`5`). `HeartBtInt (108)` in the Logon sets
the heartbeat interval in seconds; `ResetSeqNumFlag (141)` asks both sides to reset sequence
numbers; `PossDupFlag (43)` marks a retransmission. A sequence number higher than expected leads
to a ResendRequest; the reply is the missed messages with `PossDupFlag` set, or a SequenceReset
that skips administrative messages (gap fill).

For latency this means: the session state (sequence numbers, the store of sent messages for
resends) is on the send path of every order. The store must not block the sender on a disk write,
and recovery logic must be tested as hard as the normal path, because that is where sessions fail.

### A parser that does not allocate

A general FIX engine builds a message object: a container of fields, each a string. That allocates
several times per message. A hot path does not need the object; it needs to frame the message,
validate it, and read a handful of fields. The parser below does that with `std::string_view`s into
the receive buffer and `std::from_chars` (C++17: no locale, no allocation, no exceptions). It
reports an incomplete message as `need_more`, so it fits a TCP read loop directly. A counting
`operator new` proves the claim.

```cpp
// C++20
// A FIX tag=value parser that does not allocate: it frames one message in a receive buffer,
// checks BodyLength (9) and CheckSum (10), and yields fields as views into the buffer.
#include <array>
#include <charconv>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <new>
#include <optional>
#include <string_view>
#include <system_error>

namespace {
std::size_t heap_allocations = 0;
}

// Counting replacement, to prove the claim in the title.
void* operator new(std::size_t size) {
    ++heap_allocations;
    if (void* memory = std::malloc(size)) return memory;
    throw std::bad_alloc();
}
void operator delete(void* memory) noexcept { std::free(memory); }
void operator delete(void* memory, std::size_t) noexcept { std::free(memory); }

namespace {

constexpr char soh = '\x01';  // the field delimiter

struct Field {
    int tag = 0;
    std::string_view value;  // points into the receive buffer: valid only while those bytes stay put
};

enum class Status {
    complete,      // one whole, valid message at the start of the buffer
    need_more,     // a prefix of a message: read more bytes and call again
    malformed,     // not FIX framing: the session must be dropped
    bad_checksum,
};

template <typename Integer>
[[nodiscard]] std::optional<Integer> parse_integer(std::string_view text) noexcept {
    Integer value{};
    const auto [end, error] = std::from_chars(text.data(), text.data() + text.size(), value);
    if (error != std::errc{} || end != text.data() + text.size()) return std::nullopt;
    return value;
}

// Decimal text to a scaled integer: "412.35" with scale 4 gives 4123500. No floating point,
// so no rounding. Rejects more fractional digits than the scale holds. Overflow is not checked here.
[[nodiscard]] std::optional<std::int64_t> parse_decimal(std::string_view text, int scale) noexcept {
    const bool negative = !text.empty() && text.front() == '-';
    if (negative) text.remove_prefix(1);
    if (text.empty()) return std::nullopt;
    std::int64_t value = 0;
    int fraction_digits = -1;  // -1 until the decimal point is seen
    for (const char c : text) {
        if (c == '.') {
            if (fraction_digits >= 0) return std::nullopt;
            fraction_digits = 0;
        } else if (c >= '0' && c <= '9') {
            if (fraction_digits >= 0 && ++fraction_digits > scale) return std::nullopt;
            value = value * 10 + (c - '0');
        } else {
            return std::nullopt;
        }
    }
    for (int i = fraction_digits < 0 ? 0 : fraction_digits; i < scale; ++i) value *= 10;
    return negative ? -value : value;
}

class Message {
public:
    // Frames and validates the message that starts at buffer[0].
    [[nodiscard]] static Status parse(std::string_view buffer, Message& out) noexcept {
        // "8=<BeginString>|9=<BodyLength>|" always comes first, in this order.
        if (buffer.size() < 2) return Status::need_more;
        if (buffer.substr(0, 2) != "8=") return Status::malformed;
        const std::size_t begin_end = buffer.find(soh);
        if (begin_end == std::string_view::npos) return buffer.size() > 32 ? Status::malformed : Status::need_more;
        if (buffer.size() < begin_end + 3) return Status::need_more;
        if (buffer.substr(begin_end + 1, 2) != "9=") return Status::malformed;
        const std::size_t length_end = buffer.find(soh, begin_end + 3);
        if (length_end == std::string_view::npos) {
            return buffer.size() > begin_end + 16 ? Status::malformed : Status::need_more;
        }
        const auto body_length = parse_integer<std::size_t>(buffer.substr(begin_end + 3, length_end - begin_end - 3));
        if (!body_length || *body_length > max_body) return Status::malformed;

        // BodyLength counts the bytes after its own delimiter up to and including the
        // delimiter before the CheckSum field. The trailer is exactly "10=ddd|": 7 bytes.
        const std::size_t body_begin = length_end + 1;
        const std::size_t trailer = body_begin + *body_length;
        if (buffer.size() < trailer + 7) return Status::need_more;
        const std::string_view check = buffer.substr(trailer, 7);
        if (check.substr(0, 3) != "10=" || check[6] != soh) return Status::malformed;
        const auto declared = parse_integer<unsigned>(check.substr(3, 3));
        if (!declared) return Status::malformed;

        // CheckSum: the sum of every byte before the CheckSum field, modulo 256.
        unsigned sum = 0;
        for (const char c : buffer.substr(0, trailer)) sum += static_cast<unsigned char>(c);
        if (sum % 256 != *declared) return Status::bad_checksum;

        out.begin_string_ = buffer.substr(2, begin_end - 2);
        out.body_ = buffer.substr(body_begin, *body_length);
        out.size_ = trailer + 7;
        return Status::complete;
    }

    [[nodiscard]] std::string_view begin_string() const noexcept { return begin_string_; }
    [[nodiscard]] std::size_t size() const noexcept { return size_; }  // bytes consumed from the buffer

    // Visits the fields in wire order, which is significant inside repeating groups.
    // Returns false if a field is not "<digits>=<value><SOH>".
    template <typename Visitor>
    [[nodiscard]] bool for_each_field(Visitor&& visit) const {
        std::string_view rest = body_;
        while (!rest.empty()) {
            const std::size_t equals = rest.find('=');
            const std::size_t end = rest.find(soh);
            if (equals == std::string_view::npos || end == std::string_view::npos || equals > end) return false;
            const auto tag = parse_integer<int>(rest.substr(0, equals));
            if (!tag || *tag <= 0) return false;
            visit(Field{*tag, rest.substr(equals + 1, end - equals - 1)});
            rest.remove_prefix(end + 1);
        }
        return true;
    }

    // First occurrence of a tag. Linear: for a few lookups; a hot path visits once and switches on the tag.
    [[nodiscard]] std::optional<std::string_view> find(int tag) const {
        std::optional<std::string_view> result;
        const bool well_formed = for_each_field([&](const Field& field) {
            if (field.tag == tag && !result) result = field.value;
        });
        return well_formed ? result : std::nullopt;
    }

private:
    static constexpr std::size_t max_body = 64 * 1024;  // refuse absurd lengths before waiting for them

    std::string_view begin_string_;
    std::string_view body_;
    std::size_t size_ = 0;
};

// Test helper: writes "8=..|9=..|<body>10=ddd|" into a fixed buffer and returns the length.
std::size_t build(std::array<char, 512>& out, std::string_view begin_string, std::string_view body) {
    int length = std::snprintf(out.data(), out.size(), "8=%.*s%c9=%zu%c%.*s", static_cast<int>(begin_string.size()),
                               begin_string.data(), soh, body.size(), soh, static_cast<int>(body.size()), body.data());
    unsigned sum = 0;
    for (int i = 0; i < length; ++i) sum += static_cast<unsigned char>(out[static_cast<std::size_t>(i)]);
    length += std::snprintf(out.data() + length, out.size() - static_cast<std::size_t>(length), "10=%03u%c",
                            sum % 256, soh);
    return static_cast<std::size_t>(length);
}

}  // namespace

int main() {
    // NewOrderSingle (35=D): buy 100 MSFT at 412.35, limit order.
    constexpr std::string_view body =
        "35=D\x01" "49=BUYSIDE\x01" "56=VENUE\x01" "34=7\x01" "52=20261126-14:30:00.000\x01"
        "11=ORDER-1\x01" "55=MSFT\x01" "54=1\x01" "38=100\x01" "40=2\x01" "44=412.35\x01";
    std::array<char, 512> wire{};
    const std::size_t one = build(wire, "FIX.4.4", body);
    // A second message directly behind the first, as a TCP read may deliver it.
    std::array<char, 512> second{};
    const std::size_t two = build(second, "FIX.4.4", "35=0\x01" "49=BUYSIDE\x01" "56=VENUE\x01" "34=8\x01");
    std::array<char, 1024> stream{};
    for (std::size_t i = 0; i < one; ++i) stream[i] = wire[i];
    for (std::size_t i = 0; i < two; ++i) stream[one + i] = second[i];
    const std::string_view received(stream.data(), one + two);

    const std::size_t allocations_before = heap_allocations;

    Message order;
    const Status first_status = Message::parse(received, order);
    int fields = 0;
    char message_type = '?';
    std::int64_t price = 0;
    std::int64_t quantity = 0;
    std::string_view symbol;
    const bool well_formed = order.for_each_field([&](const Field& field) {
        ++fields;
        switch (field.tag) {
        case 35: message_type = field.value.empty() ? '?' : field.value.front(); break;
        case 38: quantity = parse_integer<std::int64_t>(field.value).value_or(-1); break;
        case 44: price = parse_decimal(field.value, 4).value_or(-1); break;
        case 55: symbol = field.value; break;
        default: break;
        }
    });

    Message heartbeat;
    const Status second_status = Message::parse(received.substr(order.size()), heartbeat);
    const Status partial_status = Message::parse(received.substr(0, one - 5), heartbeat);

    std::array<char, 512> corrupt = wire;
    corrupt[one - 20] ^= 0x01;  // flip one bit in the body
    Message rejected;
    const Status corrupt_status = Message::parse(std::string_view(corrupt.data(), one), rejected);

    const std::size_t allocations = heap_allocations - allocations_before;

    std::printf("%.*s type %c %.*s qty %lld price %lld (scale 4), %d fields, %zu allocations\n",
                static_cast<int>(order.begin_string().size()), order.begin_string().data(), message_type,
                static_cast<int>(symbol.size()), symbol.data(), static_cast<long long>(quantity),
                static_cast<long long>(price), fields, allocations);

    const bool ok = first_status == Status::complete && well_formed && order.size() == one && fields == 11 &&
                    message_type == 'D' && symbol == "MSFT" && quantity == 100 && price == 4'123'500 &&
                    second_status == Status::complete && heartbeat.find(35) == std::string_view("0") &&
                    partial_status == Status::need_more && corrupt_status == Status::bad_checksum &&
                    parse_decimal("1.23456", 4) == std::nullopt && parse_decimal("-0.5", 2) == -50 &&
                    allocations == 0;
    return ok ? 0 : 1;
}
```

Limits of the example, stated so nobody ships it as an engine: no data fields with embedded SOH, no
repeating-group structure (the visitor sees fields in order and the caller must interpret groups),
no session layer, no validation of required tags, no overflow check in the decimal parser. The
views are valid only until the receive buffer is compacted or overwritten: copy what must outlive
the buffer.

Encoding follows the same rule in reverse: format into a preallocated buffer with `std::to_chars`,
keep the constant prefix of each message type ready, and patch in sequence number, body length and
checksum. Do not build an order with string concatenation or `std::format` returning `std::string`.

### QuickFIX and commercial engines

- **QuickFIX** (C++, quickfixengine.org; version 1.16.0 released 2026-05-09 on GitHub; its own
  BSD-style "QuickFIX Software License" with an acknowledgement clause) implements FIX 4.0 to 5.0
  SP2 and FIXT 1.1 with session management, message stores and logging. Its message model stores
  fields in containers of field objects holding strings (`FieldMap.h`), so parsing and building
  allocate. It is a sound choice for a session that is not latency-critical and a reference for
  behaviour; measure before putting it on a hot path.
- **Commercial engines.** OnixS, named in many requirement lists, describes its products on its
  site as FIX Engine SDKs for C++, .NET and Java and venue-specific market-data and order-entry
  handler SDKs (for example for CME's market data and binary order entry). No performance
  statement is made here about any vendor: evaluate on your own traffic and hardware.

## 3. FAST in outline

FAST (FIX Adapted for STreaming) is the FIX Trading Community's compression-oriented binary
encoding for market data; the published specification is version 1.1 with a 1.2 extension. Its
aim, in the community's words, is efficient use of bandwidth for high-volume feeds. A FAST stream
is decoded with templates supplied by the venue; a presence map says which fields a message
carries, and field operators (such as delta) encode a field relative to a previous value kept in
a dictionary (these are the terms used in the open-source QuickFAST decoder). The consequences:

- decoding is **stateful and sequential**: a field cannot be read without decoding those before it,
  and a lost packet invalidates the dictionary state until a reset;
- it trades CPU for bandwidth, which suited the links of its time.

Newer feeds use fixed-layout encodings (SBE, ITCH-style) that cost more bytes and far less CPU.
Expect FAST only on feeds that have not migrated.

## 4. SBE

Simple Binary Encoding is the FIX community's fixed-layout binary encoding, designed for low
latency: version 1.0 is the final technical specification (2016, errata 2018), 2.0 exists as
release candidates, and the FIX site lists it as ISO/IEC 25390:2025.

How it works, from the specification:

- **A message schema (XML)** defines types, messages and their fields. Fields have fixed offsets
  in a root block; by default there is no padding between them, and a schema may set explicit
  offsets or a larger `blockLength` to align or to reserve space.
- **Byte order** is a schema attribute, `byteOrder`, with `littleEndian` as the default.
- **A message header** precedes each message and carries at least the root block length, the
  template ID, the schema ID and the schema version. Its layout is itself defined in the schema
  (the `messageHeader` composite). The commonly used header is four `uint16` fields, 8 bytes; the
  2.0 release candidates recommend a 12-byte header that adds group and variable-length field
  counts (on 2026-11-26 the `v1-0-STANDARD` folder of the specification repository showed the
  12-byte table as well, while 1.0 RC4 shows 8 bytes). **Take the header from the venue's schema,
  never from memory.**
- **Order in a message**: the fixed root block, then repeating groups (each with a dimension
  header: block length and count), then variable-length data. Fixed fields are read by offset
  without touching anything else.
- **Versioning**: a decoder skips the part of a block it does not know, using the block length
  from the wire; new fields are appended and marked with the version that introduced them.
- **Null values** are reserved values of each type, not a presence bit.
- The **Simple Open Framing Header** can wrap messages on a stream and names the encoding
  (0xEB50 for SBE 1.0 little-endian, 0x5BE0 for big-endian).

**The implementation** most projects use is the one started by Real Logic, now at
github.com/aeron-io/simple-binary-encoding (Apache-2.0; 1.42.1 released 2026-11-23). Its `sbe-tool`
(a Java program) reads the schema and generates codecs for Java, C, C++, C#, Go and Rust. The
generated C++ codecs are flyweights: they wrap a buffer and read or write fields at their offsets,
converting byte order as needed, without allocating. Rules for using them:

- generate the code in the build from the venue's schema file, and keep the schema under version
  control next to the certification evidence;
- read repeating groups and variable-length fields in the order they are defined, because a
  flyweight walks them with a cursor;
- check the template ID, schema ID and version from the header before decoding, and bound every
  group count against the remaining buffer.

## 5. Nasdaq ITCH and OUCH

- **TotalView-ITCH 5.0** is Nasdaq's outbound order-level market-data feed. Messages are
  fixed-layout per type, identified by a one-byte type at offset 0. "All integer fields are
  big-endian (network byte order) binary encoded numbers", unsigned unless noted; alpha fields are
  ASCII, left justified and padded with spaces; prices are integers with a stated number of
  implied decimal places; timestamps are nanoseconds since midnight. Instruments are identified by
  a stock locate code, intended to be used as an array index. The message types cover system
  events, the stock directory, add order (with and without attribution), order executed, cancel,
  delete, replace, trades and auction information.
- **Delivery**: Nasdaq offers the feed over MoldUDP64 (multicast, with retransmission requests) and
  over SoupBinTCP. ITCH itself has no sequence number field: the framing layer sequences messages.
- **OUCH 5.0** is the order-entry protocol: fixed-length messages per type, "binary formatted,
  big-endian" numeric fields, prices with 4 implied decimals, plus an optional appendage of
  tag-length-value elements. Each order is identified by a `UserRefNum` that must be unique and
  strictly increasing per port through the day. Host-to-client messages are sequenced and carried
  by SoupBinTCP; client-to-host messages are not guaranteed by the protocol and "are designed so
  that they can be benignly resent".
- **SoupBinTCP** frames messages on TCP with a length prefix and a packet type, counts sequenced
  messages implicitly from 1, lets a client log in again with its next expected sequence number to
  resume, and requires heartbeats from both sides after one second of silence.

Building a book from ITCH is a matter of applying every order event in sequence; a missed message
corrupts the book silently, which is why gap handling comes first
(`references/udp-multicast-market-data.md`).

## 6. CME MDP 3.0

CME Globex market data (MDP 3.0) is SBE-encoded and sent over UDP multicast. From CME's client
documentation:

- each UDP packet starts with a **binary packet header**: `MsgSeqNum` (uInt32, "a unique sequence
  number given to each packet sent") and `SendingTime` (uInt64, UTC, nanoseconds since the Unix
  epoch). Sequence numbers count packets per channel, not messages;
- the header is followed by one or more messages, each with a message size field and the SBE
  message header, then the SBE body (root block, groups);
- the encoding is CME's SBE schema, little-endian ("CME SBE version 1.0 little-endian" in the
  technical-header page); the schema file is published by CME and changes with notice;
- incremental data is sent on two UDP feeds; when a packet is missed on both, the documented
  recovery uses a snapshot (market recovery) feed whose `LastMsgSeqNumProcessed (369)` gives the
  incremental sequence number to resume from, discarding buffered increments below it.

The arbitration logic of `references/udp-multicast-market-data.md` applies with the packet sequence
number as the key. Field offsets and template IDs come from the current schema, not from this file.

## 7. Aeron

Aeron (Apache-2.0; github.com/aeron-io/aeron; 1.54.3 released 2026-11-25) is a message transport,
not an exchange protocol: "efficient reliable UDP unicast, UDP multicast, and IPC message
transport", with Java, C and C++ clients. Its documentation describes:

- a **media driver** that owns the sockets and replicates ordered **log buffers** between
  processes or machines; applications use **publications** and **subscriptions**, which read and
  write shared-memory log buffers;
- transport over UDP and over IPC (shared memory on one machine);
- **Archive** (recording and replay of streams) and **Cluster** (replicated state machines with
  Raft) as further modules;
- SBE as its companion codec.

Aeron is owned by Adaptive, which also sells proprietary additions (its README names kernel bypass
with DPDK among them); the open-source driver's documentation says UDP can be offloaded to
OpenOnload. Use it for communication between your own components (strategy to gateway, replication
to a standby), where you choose the protocol. The exchange-facing side speaks the exchange's
protocol.

## 8. Choosing an encoding for your own messages

| Need | Choice | Reason |
|---|---|---|
| lowest decode cost, fixed fields, both ends under your control | SBE, or hand-written fixed layouts with the pattern of section 1 | fields at fixed offsets; no parsing |
| schema evolution, many languages, moderate latency | FlatBuffers or Cap'n Proto | zero-copy access with versioning (`.claude/skills/advanced-cpp-engineering/references/networking-kernel-bypass.md`) |
| interoperability with counterparties | FIX tag=value | everyone has it; pay the parsing cost off the critical path where possible |
| logs and tools read by people | text | not on the hot path |

## 9. Mistakes

| Mistake | What goes wrong | Correct form |
|---|---|---|
| `auto* m = reinterpret_cast<const AddOrder*>(data);` | no object of that type exists there; misaligned access; native byte order assumed | `memcpy` into a wire struct of byte arrays, convert per field |
| a natural-alignment struct "matching" the wire | padding shifts every field after the first gap | byte-array members and `static_assert(sizeof ...)` |
| `ntohl` on a field read through a cast pointer | fixes the byte order, not the undefined behaviour | read the bytes first, then swap |
| forgetting that SBE is little-endian by default and ITCH big-endian | plausible but wrong numbers | take the byte order from the specification, encode it in the field type |
| trusting length, count and offset fields | out-of-bounds reads | check each against the bytes actually received |
| prices as `double` | rounding; slow conversions | scaled integers |
| `std::stoi`, `atof`, `std::string` per FIX field | allocations and locale work per field | `std::from_chars` on views |
| splitting a FIX message on SOH without honouring data fields | corrupt parse of messages carrying raw data | take data fields by their length |
| verifying neither BodyLength nor CheckSum | a framing error propagates into the stream | validate, and drop the session on failure |
| keeping `string_view`s after the buffer is reused | dangling views | copy what must persist |
| hard-coding an SBE header size or template layout | breaks at the next schema update | generate from the venue's schema |
| applying ITCH or MDP messages after an undetected gap | a silently wrong book | sequence check before decode |

## Sources

- fixtrading.org: "FIX Protocol" (versions, FIX Latest, supported legacy versions), "Technical
  Standards" (tagvalue ISO 3531-1, session layer ISO 3531-2, FIXT, FIXP, SOFH, SBE as ISO/IEC
  25390:2025, FAST), "FAST" (specification 1.1, extension 1.2), "Legacy FIX specifications".
- github.com/FIXTradingCommunity/fix-simple-binary-encoding: `README.md`, `v1-0-STANDARD/doc`,
  `v1-0-RC4/doc`, `v2-0-RC3/doc` (message structure, field encoding, schema attributes).
- github.com/aeron-io/simple-binary-encoding: `README.md`, wiki "FIX SBE XML Primer", releases.
- FIX 4.4 and FIXT 1.1 field definitions (tags 8, 9, 10, 34, 35, 43, 108, 141, 1128, 1137) as
  reproduced in the OnixS FIX dictionary (onixs.biz/fix-dictionary); the checksum arithmetic
  cross-checked against QuickFIX `src/C++/Message.h` (`checkSum`: sum modulo 256).
- github.com/quickfix/quickfix: `README.md`, `LICENSE`, `src/C++/Message.h`, `FieldMap.h`, releases.
- github.com/objectcomputing/quickfast: `src/Codecs` (presence map, field operators, dictionaries).
- nasdaqtrader.com: "Nasdaq TotalView-ITCH 5.0", "OUCH 5.0 Order Entry Specification" (updated
  October 2025), "MoldUDP64 Protocol Specification V 1.00", "SoupBinTCP".
- cmegroupclientsite.atlassian.net: "MDP 3.0 - SBE Technical Headers", "MDP 3.0 - Packet Structure
  with Event Based Messaging", "MDP 3.0 - Simple Binary Encoding".
- github.com/aeron-io/aeron `README.md`; aeron.io documentation, "Aeron Transport overview".
- onixs.biz (product descriptions).
- cppreference: `std::bit_cast`, `std::byteswap`, `std::endian`, `std::from_chars`.
