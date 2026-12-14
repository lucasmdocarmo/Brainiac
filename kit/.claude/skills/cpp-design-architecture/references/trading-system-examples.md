# Domain examples: order book, feed handler, pre-trade risk check

Three components of a trading-style system, written to the rules of this skill: values and
fixed-size state, no allocation or locks on the per-message path, failures as values, ports as
templates, and every design choice stated with what it costs. The wire format, the venue codes and
the limits are invented for the examples; nothing here describes a real exchange protocol. The
networking side (sockets, multicast, kernel bypass) is in
`.claude/skills/cpp-low-latency-networking/SKILL.md`, decoding real wire formats (SBE, FIX, ITCH-style
binary) in its `references/wire-protocols-and-codecs.md`, and general serialization formats and
messaging clients in `.claude/skills/cpp-data-messaging/SKILL.md`.

## Contents

1. Order book: price levels in flat arrays
2. Feed handler: decode, sequence, apply
3. Pre-trade risk check
4. How to measure these components
5. Sources

## 1. Order book: price levels in flat arrays

A market-by-price book stores the total quantity at each price. When prices are integer ticks and
trading stays within a known range, each side can be an array indexed by `price - base`: an update
is one array write, and the best price is found by scanning a bitmap of occupied levels a word (64
levels) at a time.

```cpp
// C++20
#include <array>
#include <bit>
#include <cassert>
#include <cstddef>
#include <cstdint>
#include <optional>

enum class Side : std::uint8_t { bid, ask };
struct Level { std::int64_t price; std::int64_t qty; };

// Market-by-price book for one instrument. Prices are integer ticks inside a fixed window
// [base, base + Levels). Each side is a flat array indexed by (price - base), plus one bit per
// level so that the next best level is found a word (64 levels) at a time.
template <std::size_t Levels>
class PriceLevelBook {
    static_assert(Levels % 64 == 0);
    static constexpr std::size_t words = Levels / 64;

    struct SideData {
        std::array<std::int64_t, Levels> qty{};
        std::array<std::uint64_t, words> used{};
    };

public:
    explicit PriceLevelBook(std::int64_t base_price) : base_(base_price) {}

    // qty == 0 removes the level. Returns false when the price is outside the window: the
    // caller re-centres the book or falls back to a slower structure (a cold path).
    bool set(Side side, std::int64_t price, std::int64_t qty) noexcept {
        const std::int64_t idx = price - base_;
        if (idx < 0 || idx >= static_cast<std::int64_t>(Levels)) [[unlikely]] return false;
        const auto i = static_cast<std::size_t>(idx);
        SideData& s = side == Side::bid ? bids_ : asks_;
        s.qty[i] = qty;
        const std::uint64_t bit = std::uint64_t{1} << (i % 64);
        s.used[i / 64] = qty != 0 ? (s.used[i / 64] | bit) : (s.used[i / 64] & ~bit);
        return true;
    }

    // Highest bid: scan words from the top; each step skips 64 empty levels.
    std::optional<Level> best_bid() const noexcept {
        for (std::size_t w = words; w-- > 0;)
            if (const std::uint64_t m = bids_.used[w])
                return level(bids_, w * 64 + 63 - static_cast<std::size_t>(std::countl_zero(m)));
        return std::nullopt;
    }

    // Lowest ask: scan words from the bottom.
    std::optional<Level> best_ask() const noexcept {
        for (std::size_t w = 0; w < words; ++w)
            if (const std::uint64_t m = asks_.used[w])
                return level(asks_, w * 64 + static_cast<std::size_t>(std::countr_zero(m)));
        return std::nullopt;
    }

private:
    Level level(const SideData& s, std::size_t i) const noexcept {
        return Level{base_ + static_cast<std::int64_t>(i), s.qty[i]};
    }

    std::int64_t base_;
    SideData bids_;
    SideData asks_;
};

int main() {
    static PriceLevelBook<4096> book{100'000};  // static: about 65 KB, kept off the stack
    assert(!book.best_bid() && !book.best_ask());

    // set() writes the book, so it is called outside assert (NDEBUG removes what is inside).
    if (!book.set(Side::bid, 100'990, 300) || !book.set(Side::bid, 100'995, 200) ||
        !book.set(Side::ask, 101'005, 100) || !book.set(Side::ask, 101'500, 900))
        return 1;  // a price outside the window: the caller's cold path
    assert(book.best_bid().value_or(Level{}).price == 100'995);
    assert(book.best_ask().value_or(Level{}).price == 101'005);

    if (!book.set(Side::ask, 101'005, 0)) return 1;  // best ask traded away
    assert(book.best_ask().value_or(Level{}).price == 101'500);
    assert(book.best_ask().value_or(Level{}).qty == 900);
    if (book.set(Side::bid, 99'000, 10)) return 1;  // outside the window: must be reported, not written
    static_assert(sizeof(PriceLevelBook<4096>) == 8 + 2 * (4096 * 8 + 64 * 8));
}
```

Design notes and costs:

- **Integer ticks, not floating-point prices.** Indexing, comparison and replay are exact
  (`low-latency-architecture.md`, section 5). Conversion to and from the venue's price format happens
  once, in the feed handler.
- **Updates are O(1); the best-price query scans at most 64 words per side** (`std::countl_zero`
  and `std::countr_zero`, C++20 `<bit>`, find the bit inside a word). Keeping the index of the best
  level in a member and rescanning only when that level empties makes the common query O(1); it was
  left out to keep the example short, and whether it pays is a measurement.
- **The window is a design parameter.** It must cover the prices seen in a session; an update outside
  it returns `false`, and the caller takes a cold path (re-centre by shifting the arrays, or fall back
  to an ordered map for the far levels). Size the window from historical data, not by guess.
- **Memory**: 66,568 bytes for 4096 levels per side with 8-byte quantities (the `static_assert`).
  Whether the hot part of that stays in the cache depends on how far from the best price updates
  land; a 4-byte quantity halves it where the venue's quantities fit. Check with `perf stat -d` on a
  replay (section 4).
- **No pointers, no allocation**: the book is one object, copyable for snapshots, trivially
  relocatable in memory, and identical in live and replay runs.
- **Market-by-order** (every order kept) adds an order-id lookup (a pre-sized open-addressing hash
  map, such as Boost's `unordered_flat_map` reserved at start-up: `boost-in-modern-code.md`) and a
  FIFO per level, held as indices into a pre-allocated pool rather than heap nodes
  (`.claude/skills/cpp-memory-allocators/SKILL.md`).

## 2. Feed handler: decode, sequence, apply

The feed handler is the trust boundary: bytes from the network become validated, typed updates, and
the sequence numbers decide whether the book may be trusted at all.

```cpp
// C++20
#include <array>
#include <bit>
#include <cassert>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <span>
#include <vector>

// Wire format of this example feed (invented for the example): little-endian, packed.
//   header: u32 seq, u8 type, u8 side, u16 reserved
//   body (type 1, level update): i64 price, i64 qty
inline constexpr std::size_t header_size = 8;
inline constexpr std::size_t update_size = header_size + 16;
static_assert(std::endian::native == std::endian::little, "decode assumes a little-endian host");

template <class T>
T load(const std::byte* p) noexcept {  // memcpy: no alignment or aliasing assumptions
    T v;
    std::memcpy(&v, p, sizeof v);
    return v;
}

enum class Side : std::uint8_t { bid, ask };  // the same type as the book's
enum class FeedState : std::uint8_t { live, recovering };

template <class Book>
concept LevelSink = requires(Book& b, Side side, std::int64_t price, std::int64_t qty) {
    { b.set(side, price, qty) } -> std::same_as<bool>;
};

template <LevelSink Book>
class FeedHandler {
public:
    explicit FeedHandler(Book& book) : book_(book) {}

    // One datagram may carry several messages. Malformed input is counted, never trusted.
    void on_datagram(std::span<const std::byte> d) noexcept {
        while (d.size() >= update_size) {
            const auto seq = load<std::uint32_t>(d.data());
            const auto type = load<std::uint8_t>(d.data() + 4);
            const auto side = load<std::uint8_t>(d.data() + 5);
            if (type != 1 || side > 1) { ++malformed_; return; }
            on_update(seq, side, load<std::int64_t>(d.data() + 8), load<std::int64_t>(d.data() + 16));
            d = d.subspan(update_size);
        }
        if (!d.empty()) ++malformed_;
    }

    FeedState state() const noexcept { return state_; }
    std::uint64_t gaps() const noexcept { return gaps_; }
    std::uint64_t duplicates() const noexcept { return duplicates_; }
    std::uint64_t malformed() const noexcept { return malformed_; }

private:
    void on_update(std::uint32_t seq, std::uint8_t side, std::int64_t price, std::int64_t qty) noexcept {
        if (seq < next_seq_) { ++duplicates_; return; }  // A/B line arbitration: already applied
        if (seq > next_seq_ || state_ == FeedState::recovering) {
            // A gap: the book is no longer trustworthy. Stop applying and recover from a
            // snapshot (not shown); publishing a stale book is worse than publishing none.
            if (state_ == FeedState::live) ++gaps_;
            state_ = FeedState::recovering;
            return;
        }
        next_seq_ = seq + 1;
        if (!book_.set(static_cast<Side>(side), price, qty)) ++malformed_;  // side checked: 0 or 1
    }

    Book& book_;
    std::uint32_t next_seq_ = 1;
    FeedState state_ = FeedState::live;
    std::uint64_t gaps_ = 0, duplicates_ = 0, malformed_ = 0;
};

// Test double for the book: records the last update.
struct LastLevel {
    std::int64_t price = 0, qty = 0;
    int updates = 0;
    bool set(Side, std::int64_t p, std::int64_t q) { price = p; qty = q; ++updates; return true; }
};

std::vector<std::byte> encode(std::uint32_t seq, std::uint8_t side, std::int64_t price, std::int64_t qty) {
    std::vector<std::byte> b(update_size);
    const std::uint8_t type = 1;
    std::memcpy(b.data(), &seq, 4);
    std::memcpy(b.data() + 4, &type, 1);
    std::memcpy(b.data() + 5, &side, 1);
    std::memcpy(b.data() + 8, &price, 8);
    std::memcpy(b.data() + 16, &qty, 8);
    return b;
}

int main() {
    LastLevel book;
    FeedHandler handler{book};

    std::vector<std::byte> two = encode(1, 0, 100'995, 200);
    const std::vector<std::byte> second = encode(2, 1, 101'005, 100);
    two.insert(two.end(), second.begin(), second.end());
    handler.on_datagram(two);                                  // two messages in one datagram
    assert(book.updates == 2 && book.price == 101'005);

    handler.on_datagram(encode(2, 1, 101'005, 100));           // duplicate from the other line
    assert(handler.duplicates() == 1 && book.updates == 2);

    handler.on_datagram(encode(5, 0, 100'990, 50));            // 3 and 4 are missing
    assert(handler.state() == FeedState::recovering && handler.gaps() == 1 && book.updates == 2);

    const std::byte junk[3]{};
    handler.on_datagram(junk);
    assert(handler.malformed() == 1);
}
```

Design notes and costs:

- **Decode with `std::memcpy` into typed values**, never by casting the buffer to a struct pointer:
  the buffer has no alignment guarantee and the cast breaks the aliasing rules
  (`.claude/rules/cpp/security.md`). The `memcpy` costs nothing extra: an 8-byte load written this way
  compiled to a single `mov` from memory on GCC 16.2, Clang 23.1 and MSVC 19.51 at `-O2`/`/O2`.
- **The byte order is checked at compile time** (`std::endian`, C++20); a big-endian target would
  need `std::byteswap` (C++23) on each field.
- **Every length is checked before it is read**, and anything that does not parse is counted, not
  trusted. The handler never throws and never allocates; `std::span` carries the datagram.
- **Sequence numbers decide trust.** A number below the expected one is a duplicate (with two
  redundant lines, A/B arbitration keeps the first copy); a number above it is a gap, after which the
  book is wrong until recovered from a snapshot. The handler stops applying updates and says so in
  its state; a book that is silently stale is the expensive failure. The recovery protocol itself is
  venue-specific and not shown.
- **The book is a template parameter** (`LevelSink`), so the production instantiation calls
  `PriceLevelBook::set` directly and the test uses a double without any virtual call
  (`values-and-interfaces.md`, section 3). In production, `Side` would come from the book's header
  rather than being declared twice.
- **Counters, not logs**, on this path; a monitoring thread reads them
  (`.claude/rules/cpp/hot-path.md`).

## 3. Pre-trade risk check

Every order passes through the risk check before it leaves, so the check is on the critical path and
its failure modes are business outcomes, not exceptions.

```cpp
// C++20
#include <array>
#include <cstdint>
#include <limits>

enum class Side : std::uint8_t { buy, sell };
enum class Verdict : std::uint8_t {
    accept, bad_input, qty_limit, notional_limit, price_band, position_limit, rate_limit
};

struct Order {
    std::uint32_t instrument;
    Side side;
    std::int64_t price;  // ticks, > 0
    std::int64_t qty;    // > 0
};

struct Limits {  // loaded at start-up; replaced only between orders
    std::int64_t max_qty;
    std::int64_t max_notional;      // price * qty, in ticks
    std::int64_t band_ticks;        // allowed distance from the reference price
    std::int64_t max_position;      // absolute, per instrument, including open orders
    std::int64_t orders_per_window;
    std::int64_t window_ns;
};

// Pre-trade checks on the order path: fixed-size state, no allocation, no locks, integer only,
// and every rejection is a value, not an exception or a log line.
template <std::size_t Instruments>
class PreTradeRisk {
public:
    explicit PreTradeRisk(const Limits& l) : limits_(l) {}

    [[nodiscard]] Verdict check(const Order& o, std::int64_t reference_price, std::int64_t now_ns) noexcept {
        if (o.instrument >= Instruments || o.qty <= 0 || o.price <= 0) return Verdict::bad_input;
        if (o.qty > limits_.max_qty) return Verdict::qty_limit;
        // price * qty may overflow: compare by division instead of multiplying first.
        if (o.qty > limits_.max_notional / o.price) return Verdict::notional_limit;
        const std::int64_t distance = o.price > reference_price ? o.price - reference_price
                                                                : reference_price - o.price;
        if (distance > limits_.band_ticks) return Verdict::price_band;
        const std::int64_t signed_qty = o.side == Side::buy ? o.qty : -o.qty;
        const std::int64_t after = exposure_[o.instrument] + signed_qty;
        if (after > limits_.max_position || after < -limits_.max_position) return Verdict::position_limit;
        if (now_ns - window_start_ns_ >= limits_.window_ns) {  // fixed window rate limit
            window_start_ns_ = now_ns;
            sent_in_window_ = 0;
        }
        if (sent_in_window_ >= limits_.orders_per_window) return Verdict::rate_limit;
        // Accepted: reserve the exposure now; a cancel or reject from the venue releases it.
        ++sent_in_window_;
        exposure_[o.instrument] = after;
        return Verdict::accept;
    }

    void release(std::uint32_t instrument, std::int64_t signed_qty) noexcept {
        exposure_[instrument] -= signed_qty;
    }

private:
    Limits limits_;
    std::array<std::int64_t, Instruments> exposure_{};
    std::int64_t window_start_ns_ = std::numeric_limits<std::int64_t>::min() / 2;
    std::int64_t sent_in_window_ = 0;
};

int main() {
    const Limits limits{1'000, 50'000'000, 50, 1'500, 3, 1'000'000};
    PreTradeRisk<256> risk{limits};
    const std::int64_t ref = 10'000;
    std::int64_t t = 0;

    // check() reserves exposure and counts the rate window, so it runs outside any assert.
    int wrong = 0;
    auto expect = [&](const Order& o, Verdict want) {
        if (risk.check(o, ref, t) != want) ++wrong;
    };
    expect({7, Side::buy, 10'010, 800}, Verdict::accept);
    expect({7, Side::buy, 10'010, 1'001}, Verdict::qty_limit);
    expect({7, Side::buy, 60'000, 1'000}, Verdict::notional_limit);
    expect({7, Side::buy, 10'051, 10}, Verdict::price_band);
    expect({7, Side::buy, 10'000, 800}, Verdict::position_limit);  // 1600 > 1500
    expect({7, Side::sell, 10'000, 300}, Verdict::accept);
    expect({8, Side::buy, 10'000, 1}, Verdict::accept);
    expect({8, Side::buy, 10'000, 1}, Verdict::rate_limit);  // 4th in window
    t += 1'000'000;                                           // next window
    expect({8, Side::buy, 10'000, 1}, Verdict::accept);
    expect({999, Side::buy, 10'000, 1}, Verdict::bad_input);
    risk.release(7, 800);  // the venue rejected the first order
    expect({7, Side::buy, 10'000, 1'000}, Verdict::accept);  // -300 + 1000
    return wrong == 0 ? 0 : 1;
}
```

Design notes and costs:

- **Stateless checks first, stateful last**: input validity, size, notional and price band touch only
  the order and the limits; the position and the rate window are read and updated only for an order
  that passed them, so a rejected order changes no state.
- **Overflow is designed out.** `price * qty` can overflow `int64_t` (undefined behaviour for a signed
  type); comparing `qty > max_notional / price` cannot. That costs an integer division per order;
  GCC and Clang also offer `__builtin_mul_overflow` (GCC manual, "Integer Overflow Builtins"), which
  multiplies and reports overflow, and is not portable to MSVC. Measure before choosing.
- **Exposure is reserved on acceptance** and released when the venue rejects or the order is
  cancelled; fills move it from "open" to "position" (not shown). Two numbers per instrument, one
  owner thread, no lock.
- **The clock is a parameter**, so the rate limit is deterministic in tests and in replay
  (`low-latency-architecture.md`, section 5). The fixed window allows up to twice the rate across a
  window boundary; a token bucket or a sliding window bounds it more tightly at the cost of a little
  more state.
- **Limits change between orders**, as an event applied by the owning thread
  (`low-latency-architecture.md`, section 6), never by another thread writing into `limits_`.
- **Every rejection is a `Verdict` value**: the caller counts it, and a cold path formats and logs it.
  The function is `noexcept` and `[[nodiscard]]`.

## 4. How to measure these components

None of the three examples quotes a time: the time depends on the machine, the data and the rest of
the process. The method, on the target machine and with the release flags:

1. **Record real input** (datagrams with receive timestamps, or orders with their reference prices)
   and replay it through the component in a loop, single-threaded, pinned to an isolated core
   (`.claude/skills/cpp-os-kernel-tuning/SKILL.md`; the isolation settings are the user's to apply).
2. **Time each call** with the cycle counter or `std::chrono::steady_clock`, into an HdrHistogram;
   report p50, p99, p99.9, p99.99 and the maximum
   (`.claude/skills/cpp-profiling-observability/references/latency-measurement.md`).
3. **Explain the numbers with counters**: `perf stat -e cycles,instructions,branch-misses` and
   `perf stat -d` for cache behaviour (not executed here).
4. **Prove the absence of allocation** with a counting `operator new` that asserts zero over the
   replay (`functional-techniques.md`, section 1, explains why only zero is a portable assertion).
5. **Compare variants on the same replay** (cached best index or not, 4-byte or 8-byte quantities,
   division or overflow builtin) with `compare.py` from Google Benchmark
   (`refactoring-legacy.md`, section 5).

## 5. Sources

Checked on 2026-11-30:

- cppreference: `<bit>` (`std::countl_zero`, `std::countr_zero`, `std::endian`, C++20;
  `std::byteswap`, C++23), `std::span`, `std::memcpy`, signed integer overflow (undefined
  behaviour), C++23 compiler-support table (`std::byteswap`).
- GCC manual: "Integer Overflow Builtins".
- The three examples were compiled with warnings as errors on GCC 16.2, Clang 23.1 (libstdc++ and
  libc++) and MSVC 19.51, and run, also under AddressSanitizer and UndefinedBehaviorSanitizer; the
  assembly of the `memcpy` load was read on the three compilers.
- Book consulted for topics: *Introduction to C++ for Financial Engineers* (payoff and strategy
  chapters); no code or domain data was taken from it.
