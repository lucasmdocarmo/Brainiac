# JSON and text parsing: simdjson, hand-written state machines, parser generators

Checked on 2026-11-30 against the simdjson 5.3.0 documentation (`doc/basics.md`,
`doc/ondemand_design.md`, `doc/performance.md`, `doc/implementation-selection.md`) and headers,
the NATS protocol documentation and the nats.c 3.15.0 parser source, the PEGTL 4.0.2 changelog
and installation guide, the ANTLR 4.13.2 C++ target documentation, the tree-sitter 0.27.2 README,
the LLVM ORC documentation, and cppreference. The two examples were compiled and run as stated next
to them. No parsing speed is quoted: it depends on the documents, the CPU and the compiler flags,
and section 6 gives the method to measure it.

Binary codecs for market data (SBE, FIX tag=value, ITCH, MDP 3.0) and the rules for decoding bytes
into values are in `.claude/skills/cpp-low-latency-networking/references/wire-protocols-and-codecs.md`.
The security rules for any parser at a trust boundary are in
`.claude/skills/cpp-security-hardening/references/input-handling.md`; this file assumes them.

## 1. Where text parsing belongs

Text formats cost a scan of every byte, number conversion and escaping rules on every message.
When both ends are yours, a schema-based binary format avoids most of that (`serialization-formats.md`).
JSON and text protocols stay where the other end decides: exchange REST and WebSocket feeds, cloud
and database HTTP APIs, configuration, text protocols such as NATS, Redis (RESP) and STOMP. There,
the rules are:

- **Parse once, at the edge, into fixed types.** The hot path receives a struct of integers and
  fixed arrays, never a document object or a string to look things up in.
- **Numbers that are money stay exact**: decimal text into scaled integers, rejecting what does not
  fit, never through `double` (the example in section 3).
- **Reuse every buffer**: the parser, the receive buffer and any scratch space are allocated at
  start-up and reused for every message.
- **Bound everything** the input controls: message size, nesting depth, field count, string length.
- **Reject trailing bytes and missing required fields**, so that a truncated or concatenated
  message is an error, not a partial success.

## 2. simdjson

simdjson (github.com/simdjson/simdjson; 5.3.0 released 2026-11-22; Apache-2.0 or MIT at the
user's choice) parses JSON with SIMD instructions. Two APIs:

- **DOM** (`simdjson::dom::parser`): parses and validates the whole document into a tape, then lets
  you navigate it freely. The implementation is chosen at run time from the CPU
  (`doc/implementation-selection.md`).
- **On-Demand** (`simdjson::ondemand::parser`): a forward-only iterator that parses values as you
  ask for them, into the type you ask for.

What the documentation states about On-Demand, and what follows from it:

- **It validates what you use, "but nothing else"** (`ondemand_design.md`). Bytes you skip are
  checked only for structure. Its own guidance: when JSON comes "from other systems", the DOM API,
  which "fully validates the JSON inputs", may serve you better. For an exchange feed you do not
  control, decide which you need: On-Demand plus the checks in the example (required fields,
  `at_end()`), or DOM.
- **It is forward-only**: values are consumed once; you must finish an object or array before its
  sibling; `find_field` only looks forward (in order) while `operator[]` searches in any order;
  mixing key lookups and iteration on one object needs a `reset()` in between.
- **Padding**: the input must be readable for `SIMDJSON_PADDING` bytes (64 in 5.3.0) past its end;
  the library reads that memory and never writes it. Give the receive buffer that much spare
  capacity and pass `iterate(data, length, capacity)`. `padded_input` and `std::string` inputs rely
  on reading up to the end of the memory page instead; the documentation notes that sanitizers and
  valgrind may report those reads.
- **Lifetimes**: strings come back as `std::string_view` into the input or into a buffer inside the
  parser, valid until the parser parses another document or is destroyed. Copy what you keep.
- **One document per parser at a time**; reuse the parser so that its buffers stay allocated and
  warm. A parser is not shared between threads: one per thread.
- **Capacity**: `ondemand::parser(max_capacity)` caps document size (larger ones fail with
  `CAPACITY`), and `parser.allocate(n)` sizes the buffers up front, so that the first message does
  not pay for allocation.
- **Instruction set**: On-Demand is inlined into your code and uses the kernel your compiler flags
  allow; its runtime dispatch is "limited" (`ondemand_design.md`, which recommends compiling for
  the target CPU on x64). Checked here with simdjson 5.0.2 on GCC 16.2: without `-march` flags the
  type `simdjson::ondemand::parser` is `simdjson::fallback::ondemand::parser`, the generic kernel;
  with `-march=haswell` it is `simdjson::haswell::ondemand::parser`. Whether to raise the target is
  the repo's build decision (`.claude/rules/cpp/performance.md`), and a binary built that way does not
  run on older CPUs. `simdjson::builtin_implementation()` reports the kernel of the translation
  unit that defines it: with a prebuilt simdjson library compiled without those flags it said
  `fallback` even when the example was compiled with `-march=haswell`.
- **Errors without exceptions**: every accessor returns a `simdjson_result`; `.get(value)` returns
  an `error_code`.

## 3. Example: decoding trade messages with simdjson On-Demand

<!-- test: simdjson, simdjson-asan -->
```cpp
// C++20
// Parsing JSON trade messages with simdjson On-Demand: one parser and one padded receive buffer
// reused for every message, error codes instead of exceptions, every field required, decimal
// strings converted to scaled integers, and trailing bytes rejected.
#include <simdjson.h>

#include <array>
#include <charconv>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <limits>
#include <optional>
#include <string_view>
#include <system_error>
#include <vector>

namespace feed {

struct Trade {
    std::uint64_t id = 0;
    std::int64_t price_e8 = 0;  // price x 10^8
    std::int64_t qty_e8 = 0;
    std::int64_t time_ms = 0;
    bool buyer_is_maker = false;
    std::array<char, 16> symbol{};  // copied: the parser's string views die with the next message
};

// "443.78" -> 44378000000 with 8 decimals. Digits and one optional point only; no sign, no
// exponent; more than 8 decimals or a value that does not fit is rejected, never rounded.
inline std::optional<std::int64_t> parse_e8(std::string_view text) {
    constexpr std::int64_t scale = 100'000'000;
    const std::size_t dot = text.find('.');
    const std::string_view whole = text.substr(0, dot);
    const std::string_view frac = dot == std::string_view::npos ? std::string_view{} : text.substr(dot + 1);
    if (whole.empty() || frac.size() > 8 || (dot != std::string_view::npos && frac.empty())) return std::nullopt;
    std::int64_t w = 0;
    auto r = std::from_chars(whole.data(), whole.data() + whole.size(), w);
    if (r.ec != std::errc{} || r.ptr != whole.data() + whole.size() || w < 0) return std::nullopt;
    std::int64_t f = 0;
    if (!frac.empty()) {
        r = std::from_chars(frac.data(), frac.data() + frac.size(), f);
        if (r.ec != std::errc{} || r.ptr != frac.data() + frac.size() || f < 0) return std::nullopt;
        for (std::size_t k = frac.size(); k < 8; ++k) f *= 10;
    }
    if (w > (std::numeric_limits<std::int64_t>::max() - f) / scale) return std::nullopt;
    return w * scale + f;
}

enum class Status { ok, too_large, bad_json, bad_field, missing_field, trailing_bytes };

class TradeDecoder {
public:
    explicit TradeDecoder(std::size_t max_message)
        : max_message_(max_message),
          parser_(max_message),                              // never grows past this
          rx_(max_message + simdjson::SIMDJSON_PADDING) {}   // readable padding after the data

    // Sizes the parser's internal buffers now, at start-up, instead of on the first message.
    bool warm_up() { return parser_.allocate(max_message_) == simdjson::SUCCESS; }

    // In a real feed handler the socket reads straight into rx_; the copy stands in for that.
    Status decode(std::string_view wire, Trade& out) {
        if (wire.size() > max_message_) return Status::too_large;
        std::memcpy(rx_.data(), wire.data(), wire.size());
        return parse(wire.size(), out);
    }

private:
    Status parse(std::size_t len, Trade& out) {
        using namespace simdjson;
        ondemand::document doc;
        if (parser_.iterate(rx_.data(), len, rx_.size()).get(doc) != SUCCESS) return Status::bad_json;
        ondemand::object obj;
        if (doc.get_object().get(obj) != SUCCESS) return Status::bad_json;

        unsigned seen = 0;  // one bit per required field
        for (auto field : obj) {
            std::string_view key;  // escaped_key: no unescaping, the expected keys are plain ASCII
            if (field.escaped_key().get(key) != SUCCESS) return Status::bad_json;
            ondemand::value value;
            if (field.value().get(value) != SUCCESS) return Status::bad_json;
            if (key == "s") {
                std::string_view s;
                if (value.get_string().get(s) != SUCCESS || s.empty() || s.size() >= out.symbol.size()) return Status::bad_field;
                out.symbol = {};
                std::memcpy(out.symbol.data(), s.data(), s.size());
                seen |= 1u;
            } else if (key == "t") {
                if (value.get_uint64().get(out.id) != SUCCESS) return Status::bad_field;
                seen |= 2u;
            } else if (key == "p" || key == "q") {
                std::string_view s;
                if (value.get_string().get(s) != SUCCESS) return Status::bad_field;
                const std::optional<std::int64_t> v = parse_e8(s);
                if (!v) return Status::bad_field;
                (key == "p" ? out.price_e8 : out.qty_e8) = *v;
                seen |= key == "p" ? 4u : 8u;
            } else if (key == "T") {
                if (value.get_int64().get(out.time_ms) != SUCCESS) return Status::bad_field;
                seen |= 16u;
            } else if (key == "m") {
                if (value.get_bool().get(out.buyer_is_maker) != SUCCESS) return Status::bad_field;
                seen |= 32u;
            }
            // Other keys are skipped without being parsed; On-Demand validates what it reads.
        }
        if (seen != 63u) return Status::missing_field;
        if (!doc.at_end()) return Status::trailing_bytes;
        return Status::ok;
    }

    std::size_t max_message_;
    simdjson::ondemand::parser parser_;
    std::vector<char> rx_;
};

}  // namespace feed

int main() {
    feed::TradeDecoder decoder(4096);
    if (!decoder.warm_up()) return 1;

    feed::Trade t;
    const std::string_view good =
        R"({"e":"trade","E":1700000000123,"s":"BTCUSD","t":12345,"p":"443.78","q":"0.0125","T":1700000000120,"m":true})";
    if (decoder.decode(good, t) != feed::Status::ok) return 1;
    if (t.id != 12345 || t.price_e8 != 44'378'000'000 || t.qty_e8 != 1'250'000 || !t.buyer_is_maker ||
        std::string_view(t.symbol.data()) != "BTCUSD") {
        return 1;
    }

    struct Case { std::string_view json; feed::Status want; };
    const Case cases[] = {
        {R"({"s":"ETHUSD","t":1,"p":"1.5","q":"2","T":5,"m":false})", feed::Status::ok},
        {R"({"s":"ETHUSD","t":1,"p":"1.123456789","q":"2","T":5,"m":false})", feed::Status::bad_field},
        {R"({"s":"ETHUSD","t":1,"p":"-1","q":"2","T":5,"m":false})", feed::Status::bad_field},
        {R"({"s":"ETHUSD","t":"1","p":"1","q":"2","T":5,"m":false})", feed::Status::bad_field},
        {R"({"s":"ETHUSD","t":1,"p":"1","q":"2","T":5})", feed::Status::missing_field},
        {R"({"s":"ETHUSD","t":1,"p":"1","q":"2","T":5,"m":false} {})", feed::Status::trailing_bytes},
        {R"({"s":"ETHUSD","t":1,"p":"1","q":"2","T":5,"m":fals})", feed::Status::bad_field},
        {R"({"s":"ETHUSD" "t":1})", feed::Status::bad_json},
        {R"([1,2,3])", feed::Status::bad_json},
    };
    for (const Case& c : cases) {
        if (decoder.decode(c.json, t) != c.want) {
            std::printf("unexpected status for %.*s\n", static_cast<int>(c.json.size()), c.json.data());
            return 1;
        }
    }
    const std::vector<char> huge(5000, ' ');
    if (decoder.decode(std::string_view(huge.data(), huge.size()), t) != feed::Status::too_large) return 1;

    std::puts("json checks passed");
    return 0;
}
```

Compiled without warnings and run on GCC 16.2 and Clang 23.1 (`-std=c++20 -O2`) against
simdjson 5.0.2 as provided by Compiler Explorer, and again under ASan with UBSan. The calls used
are documented unchanged for 5.3.0. On MSVC 19.51 with the same simdjson, `simdjson.h` itself
raises warnings C4100 and C4244 at `/W4 /WX`; with the library's headers treated as external
(`/external:anglebrackets /external:W0`) the example compiled without warnings and ran.

## 4. A hand-written state-machine parser, done safely

A text protocol with a small grammar (NATS, RESP, STOMP, a line-based feed) is often best served
by a parser written for it: no allocation, no generality you do not need, and every limit chosen
by you. "Done safely" means:

- **Resumable.** Bytes arrive in arbitrary chunks. The parser keeps its position in a small state
  (`enum class` plus counters) and continues on the next call; it never assumes a token is complete
  because a read returned.
- **Bounded.** Every buffer has a fixed size chosen at construction; every length taken from the
  input is compared with its limit before anything is copied or allocated
  (`max_control_line`, `max_payload`).
- **Exact about framing.** Line endings are checked, not assumed; a length-prefixed payload is
  binary-safe (it may contain CR and LF); the bytes after it are verified.
- **Numbers through `std::from_chars`** with full consumption checked, so that `12x`, `-1` for an
  unsigned field and values that overflow are all errors (`errc::invalid_argument`,
  `errc::result_out_of_range`).
- **Fails once, permanently.** After an error the position in the stream is unknown, so the parser
  stays failed and the caller closes the connection.
- **Zero copy where it is safe.** When a payload and its terminator are inside the current chunk,
  the handler gets a view into the caller's buffer; when they straddle chunks, the payload is
  copied into the parser's own buffer. Views are valid only during the callback.
- **Tested at every boundary.** Feed the same stream split at every pair of positions and byte by
  byte, and require the same events; then feed malformed and mutated input under ASan and UBSan,
  and keep a fuzz target in the build
  (`.claude/skills/cpp-debugging/references/fuzzing.md`).

Dispatch with a `switch` over the state. Claims that computed `goto` or threaded dispatch is
several times faster are workload- and CPU-dependent; if dispatch shows in a profile
(`perf stat -e branches,branch-misses`, `perf annotate`), measure the alternative.

The grammar implemented here is the server-to-client subset of the NATS protocol:
`MSG <subject> <sid> [reply-to] <#bytes>␍␊[payload]␍␊`, `PING`, `PONG`, `+OK`, `-ERR <message>` and
`INFO <json>`, operation names case-insensitive, lines ending in CR LF, control lines limited
(nats-server's `max_control_line` defaults to 4096 bytes in its source, `MAX_CONTROL_LINE_SIZE` in
`server/const.go`, and in its configuration reference; the client-protocol page still says 1024)
and payloads limited by the `max_payload` the server announces in `INFO`. Fields are separated by spaces or tabs, as the official C client's
parser accepts them (`src/parser.c` in nats.c 3.15.0).

<!-- test: run, asan -->
```cpp
// C++20
// An incremental parser for the server-to-client lines of the NATS protocol: MSG, PING, PONG,
// +OK, -ERR and INFO. Bytes arrive in chunks of any size; the parser keeps its state between
// calls, allocates nothing after construction, bounds every length before using it, and stops
// at the first byte it does not accept.
#include <algorithm>
#include <charconv>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <span>
#include <string>
#include <string_view>
#include <system_error>
#include <vector>

namespace nats {

struct Msg {
    std::string_view subject;
    std::string_view sid;
    std::string_view reply;    // empty when the message has no reply subject
    std::string_view payload;  // binary-safe; may contain CR and LF
};

enum class Error {
    none,
    line_too_long,
    bad_line_ending,
    unknown_operation,
    bad_arguments,
    payload_too_large,
    bad_payload_end,
};

struct Limits {
    std::size_t max_control_line = 4096;   // bytes, CR LF included; nats-server's default
    std::size_t max_payload = 1024 * 1024; // the server announces its limit in INFO
};

template <class H>
concept Handler = requires(H h, const Msg& m, std::string_view text) {
    h.on_msg(m);
    h.on_ping();
    h.on_pong();
    h.on_ok();
    h.on_err(text);
    h.on_info(text);
};

class Parser {
public:
    explicit Parser(const Limits& limits)
        : limits_(limits), line_(limits.max_control_line), payload_(limits.max_payload) {}

    // Feeds the next bytes of the stream. Views passed to the handler are valid only during the
    // call. After an error the parser stays failed: the position in the stream is lost, so the
    // only safe action is to close the connection.
    template <Handler H>
    Error feed(std::span<const char> in, H& handler) {
        std::size_t i = 0;
        while (i < in.size() && state_ != State::failed) {
            switch (state_) {
                case State::line: i = read_line(in, i, handler); break;
                case State::payload: i = read_payload(in, i, handler); break;
                case State::payload_cr:
                    if (in[i++] != '\r') return fail(Error::bad_payload_end);
                    state_ = State::payload_lf;
                    break;
                case State::payload_lf:
                    if (in[i++] != '\n') return fail(Error::bad_payload_end);
                    deliver(std::string_view(payload_.data(), expected_), handler);
                    break;
                case State::failed: break;
            }
        }
        return error_;
    }

private:
    enum class State { line, payload, payload_cr, payload_lf, failed };

    Error fail(Error e) {
        state_ = State::failed;
        error_ = e;
        return e;
    }

    static constexpr bool is_space(char c) { return c == ' ' || c == '\t'; }
    static constexpr char lower(char c) { return (c >= 'A' && c <= 'Z') ? static_cast<char>(c - 'A' + 'a') : c; }

    static bool equals_ignore_case(std::string_view a, std::string_view lower_b) {
        if (a.size() != lower_b.size()) return false;
        for (std::size_t k = 0; k < a.size(); ++k) {
            if (lower(a[k]) != lower_b[k]) return false;
        }
        return true;
    }

    // Splits off the next field; fields are separated by runs of spaces or tabs.
    static std::string_view next_field(std::string_view& rest) {
        std::size_t b = 0;
        while (b < rest.size() && is_space(rest[b])) ++b;
        std::size_t e = b;
        while (e < rest.size() && !is_space(rest[e])) ++e;
        const std::string_view field = rest.substr(b, e - b);
        rest.remove_prefix(e);
        return field;
    }

    // Copies bytes into the line buffer up to and including LF, then dispatches the line.
    template <class H>
    std::size_t read_line(std::span<const char> in, std::size_t i, H& handler) {
        const std::size_t avail = in.size() - i;
        const void* lf = std::memchr(in.data() + i, '\n', avail);
        const std::size_t take = lf ? static_cast<std::size_t>(static_cast<const char*>(lf) - (in.data() + i)) + 1 : avail;
        if (take > line_.size() - line_len_) {  // checked before the copy
            fail(Error::line_too_long);
            return in.size();
        }
        std::memcpy(line_.data() + line_len_, in.data() + i, take);
        line_len_ += take;
        if (lf == nullptr) return in.size();  // the line continues in the next chunk

        if (line_len_ < 2 || line_[line_len_ - 2] != '\r') {
            fail(Error::bad_line_ending);
            return in.size();
        }
        const std::string_view line(line_.data(), line_len_ - 2);
        line_len_ = 0;
        dispatch(line, handler);
        return i + take;
    }

    template <class H>
    void dispatch(std::string_view line, H& handler) {
        std::string_view rest = line;
        const std::string_view op = next_field(rest);
        if (equals_ignore_case(op, "msg")) return begin_msg(rest);
        if (equals_ignore_case(op, "ping") || equals_ignore_case(op, "pong") || equals_ignore_case(op, "+ok")) {
            if (!next_field(rest).empty()) {
                fail(Error::bad_arguments);
                return;
            }
            if (equals_ignore_case(op, "ping")) handler.on_ping();
            else if (equals_ignore_case(op, "pong")) handler.on_pong();
            else handler.on_ok();
            return;
        }
        while (!rest.empty() && is_space(rest.front())) rest.remove_prefix(1);
        if (equals_ignore_case(op, "-err")) return handler.on_err(rest);
        if (equals_ignore_case(op, "info")) return handler.on_info(rest);  // JSON, parsed elsewhere
        fail(Error::unknown_operation);
    }

    // MSG <subject> <sid> [reply-to] <#bytes>
    void begin_msg(std::string_view rest) {
        std::string_view f[5];
        std::size_t n = 0;
        while (n < 5) {
            const std::string_view field = next_field(rest);
            if (field.empty()) break;
            f[n++] = field;
        }
        if (n < 3 || n > 4) {
            fail(Error::bad_arguments);
            return;
        }
        const std::string_view size_text = f[n - 1];
        std::uint64_t size = 0;
        const auto [end, ec] = std::from_chars(size_text.data(), size_text.data() + size_text.size(), size);
        if (ec != std::errc{} || end != size_text.data() + size_text.size()) {
            fail(Error::bad_arguments);  // not a number, trailing characters, or overflow
            return;
        }
        if (size > limits_.max_payload) {
            fail(Error::payload_too_large);
            return;
        }
        // The views point into line_, which is not written again until this message is delivered.
        pending_ = Msg{f[0], f[1], n == 4 ? f[2] : std::string_view{}, {}};
        expected_ = static_cast<std::size_t>(size);
        received_ = 0;
        state_ = expected_ == 0 ? State::payload_cr : State::payload;
    }

    template <class H>
    std::size_t read_payload(std::span<const char> in, std::size_t i, H& handler) {
        const std::size_t avail = in.size() - i;
        const std::size_t need = expected_ - received_;
        // Fast path: payload and its CR LF are all in this chunk. Deliver a view into the
        // caller's buffer without copying.
        if (received_ == 0 && avail >= need + 2) {
            if (in[i + need] != '\r' || in[i + need + 1] != '\n') {
                fail(Error::bad_payload_end);
                return in.size();
            }
            deliver(std::string_view(in.data() + i, need), handler);
            return i + need + 2;
        }
        // Slow path: the payload straddles chunks. Copy it; the buffer was sized to the limit.
        const std::size_t take = std::min(avail, need);
        std::memcpy(payload_.data() + received_, in.data() + i, take);
        received_ += take;
        if (received_ == expected_) state_ = State::payload_cr;
        return i + take;
    }

    template <class H>
    void deliver(std::string_view payload, H& handler) {
        pending_.payload = payload;
        handler.on_msg(pending_);
        state_ = State::line;
    }

    Limits limits_;
    std::vector<char> line_;     // sized once, to the control-line limit
    std::vector<char> payload_;  // sized once, to the payload limit
    std::size_t line_len_ = 0;
    std::size_t expected_ = 0;
    std::size_t received_ = 0;
    Msg pending_{};
    State state_ = State::line;
    Error error_ = Error::none;
};

}  // namespace nats

// ---- tests --------------------------------------------------------------------------------

struct Recorder {
    std::string log;
    void on_msg(const nats::Msg& m) {
        log += "MSG|";
        log += m.subject;
        log += '|';
        log += m.sid;
        log += '|';
        log += m.reply;
        log += '|';
        log += m.payload;
        log += '\n';
    }
    void on_ping() { log += "PING\n"; }
    void on_pong() { log += "PONG\n"; }
    void on_ok() { log += "OK\n"; }
    void on_err(std::string_view t) { log += "ERR|"; log += t; log += '\n'; }
    void on_info(std::string_view t) { log += "INFO|"; log += t; log += '\n'; }
};

static nats::Error parse_in_pieces(std::string_view stream, std::span<const std::size_t> cuts, std::string& log) {
    nats::Parser parser(nats::Limits{.max_control_line = 1024, .max_payload = 4096});
    Recorder rec;
    std::size_t from = 0;
    nats::Error e = nats::Error::none;
    for (std::size_t k = 0; k <= cuts.size() && e == nats::Error::none; ++k) {
        const std::size_t to = k < cuts.size() ? cuts[k] : stream.size();
        e = parser.feed(std::span<const char>(stream.data() + from, to - from), rec);
        from = to;
    }
    log = rec.log;
    return e;
}

static nats::Error parse_once(std::string_view stream) {
    std::string log;
    return parse_in_pieces(stream, {}, log);
}

int main() {
    const std::string stream =
        "INFO {\"server_id\":\"x\",\"max_payload\":1048576}\r\n"
        "+OK\r\n"
        "PING\r\n"
        "MSG orders.new 1 5\r\nhello\r\n"
        "msg orders.new\t1  _INBOX.abc 12\r\nhello\r\nworld\r\n"
        "MSG empty 2 0\r\n\r\n"
        "PONG\r\n"
        "-ERR 'Stale Connection'\r\n";

    std::string whole;
    if (parse_in_pieces(stream, {}, whole) != nats::Error::none) return 1;
    const std::string expected =
        "INFO|{\"server_id\":\"x\",\"max_payload\":1048576}\n"
        "OK\nPING\n"
        "MSG|orders.new|1||hello\n"
        "MSG|orders.new|1|_INBOX.abc|hello\r\nworld\n"
        "MSG|empty|2||\n"
        "PONG\n"
        "ERR|'Stale Connection'\n";
    if (whole != expected) {
        std::printf("unexpected log:\n%s", whole.c_str());
        return 1;
    }

    // Every way of cutting the stream into three chunks gives the same events.
    std::size_t splits = 0;
    for (std::size_t a = 1; a < stream.size(); ++a) {
        for (std::size_t b = a; b < stream.size(); ++b) {
            const std::size_t cuts[] = {a, b};
            std::string log;
            if (parse_in_pieces(stream, cuts, log) != nats::Error::none || log != expected) {
                std::printf("split %zu,%zu differs\n", a, b);
                return 1;
            }
            ++splits;
        }
    }

    // Byte by byte.
    std::vector<std::size_t> every;
    for (std::size_t k = 1; k < stream.size(); ++k) every.push_back(k);
    std::string bytewise;
    if (parse_in_pieces(stream, every, bytewise) != nats::Error::none || bytewise != expected) return 1;

    // Malformed input is an error value, never undefined behaviour.
    struct Bad { std::string_view text; nats::Error want; };
    const std::string long_line = "INFO " + std::string(2000, 'x');
    const Bad bad[] = {
        {"MSG a 1 x\r\n", nats::Error::bad_arguments},
        {"MSG a 1 -1\r\n", nats::Error::bad_arguments},
        {"MSG a 1 18446744073709551616\r\n", nats::Error::bad_arguments},
        {"MSG a 1 2000000\r\n", nats::Error::payload_too_large},
        {"MSG a\r\n", nats::Error::bad_arguments},
        {"MSG a b c d 5\r\n", nats::Error::bad_arguments},
        {"PING x\r\n", nats::Error::bad_arguments},
        {"PING\n", nats::Error::bad_line_ending},
        {"FOO\r\n", nats::Error::unknown_operation},
        {"MSG a 1 3\r\nabcX\n", nats::Error::bad_payload_end},
        {long_line, nats::Error::line_too_long},
    };
    for (const Bad& b : bad) {
        if (parse_once(b.text) != b.want) {
            std::printf("wrong result for: %.40s\n", std::string(b.text).c_str());
            return 1;
        }
    }

    // Mutations of the valid stream, fed in random chunk sizes: run under ASan and UBSan.
    std::uint64_t x = 0x9e3779b97f4a7c15ULL;
    auto rnd = [&x] { x ^= x << 13; x ^= x >> 7; x ^= x << 17; return x; };
    std::size_t failures = 0;
    for (int round = 0; round < 2000; ++round) {
        std::string m = stream;
        const int edits = 1 + static_cast<int>(rnd() % 4);
        for (int e = 0; e < edits; ++e) {
            const std::size_t pos = rnd() % m.size();
            switch (rnd() % 3) {
                case 0: m[pos] = static_cast<char>(rnd() & 0xff); break;
                case 1: m.erase(pos, 1); break;
                default: m.insert(pos, 1, static_cast<char>(rnd() & 0xff)); break;
            }
        }
        std::vector<std::size_t> cuts;
        for (std::size_t at = 1 + rnd() % 16; at < m.size(); at += 1 + rnd() % 16) cuts.push_back(at);
        std::string log;
        if (parse_in_pieces(m, cuts, log) != nats::Error::none) ++failures;
    }
    std::printf("splits=%zu mutated-inputs-rejected=%zu of 2000\n", splits, failures);
    std::puts("parser checks passed");
    return 0;
}
```

Compiled without warnings and run on GCC 16.2, Clang 23.1 (`-std=c++20 -O2`) and MSVC 19.51, and
under ASan with UBSan on GCC and Clang. It checks 15,931 two-cut splits, the byte-by-byte feed,
eleven malformed inputs with their exact error, and 2,000 mutated streams.

## 5. Parser generators and libraries, in outline

| Tool | What it is (2026-11-30) | Where it fits |
|---|---|---|
| PEGTL (github.com/taocpp/PEGTL) | header-only parser combinators for parsing expression grammars, rules written as C++ types; 4.0.2 released 2026-09-21, requires C++17; licensed under the Boost Software License since 4.0.0 (2026-06-07), which also reorganised the headers and changed the API ("use the migration guide") | configuration and DSL grammars; no generator step; the grammar is checked by the compiler |
| ANTLR 4 (antlr.org; 4.13.2, August 2024) | a parser generator (a Java tool) with a C++ runtime library; the C++ target needs C++17 | DSLs and query languages with large grammars; the runtime caches its prediction DFA, shared between threads by default (`ANTLR4_USE_THREAD_LOCAL_CACHE=1` makes it per thread, trading memory for less contention) |
| tree-sitter (github.com/tree-sitter/tree-sitter; 0.27.2) | an incremental parsing library with a C runtime: re-parses only what an edit changed and keeps a usable tree despite syntax errors | editors, code tools and indexing; not built for wire protocols |
| LLVM ORC (llvm.org) | "a modular API for building JIT compilers"; `LLJIT` compiles LLVM IR, `LLLazyJIT` compiles on demand | when a rules DSL, once parsed, must run as machine code instead of being interpreted |

None of these belongs on a per-message hot path for a fixed protocol: a generated or combinator
parser is general by design. Use them for the languages your system accepts from people, and a
hand-written or generated binary decoder for the messages it receives from machines.

## 6. Measuring a parser

- Benchmark on recorded production messages, not synthetic ones: field order, string escapes and
  number formats change the cost. Report time per message as percentiles and bytes per second,
  with the CPU, the compiler and its flags.
- `perf stat -e cycles,instructions,branches,branch-misses` over the benchmark shows whether the
  cost is the scan or the branches
  (`.claude/skills/cpp-profiling-observability/references/linux-perf.md`).
- Count allocations per message with a counting `operator new`; the target is zero after warm-up.
- Run the fuzz target long enough to reach the code after every length check.

## 7. Mistakes

| Mistake | Consequence | Instead |
|---|---|---|
| a `std::string` or a document object per message | allocation per message | parse into a fixed struct; reuse the parser and buffers |
| JSON prices through `double` | rounding; values that differ from the exchange's | decimal strings into scaled integers, rejecting excess digits |
| keeping a `std::string_view` from simdjson after the next `iterate` | dangling view | copy what must persist |
| simdjson input without padding capacity | reads past the buffer | allocate `SIMDJSON_PADDING` spare bytes and pass the capacity |
| assuming On-Demand validated the whole document | malformed parts that were skipped go unnoticed | check required fields and `at_end()`, or use DOM for full validation |
| a parser that assumes each `read` returns whole messages | corrupt parse under load or on slow links | a resumable state machine, tested at every split point |
| `std::stoi` / `atoi` on a length field | exceptions, locale, silent overflow | `std::from_chars` with full-consumption and range checks |
| continuing after a parse error | the stream position is lost; later messages are misread | stay failed; close the connection |
| copying a payload that is already contiguous in the receive buffer | a copy per message for nothing | a view when the payload and its terminator are in the chunk |

## Sources

- simdjson 5.3.0: `README.md` (licence), `doc/basics.md` (input padding, parser and document
  scope, `string_view` lifetime, forward-only rules, `at_end`, error codes), `doc/ondemand_design.md`
  ("Validate What You Use", applicability, CPU selection), `doc/performance.md` (parser reuse,
  `max_capacity`, `allocate`), `doc/implementation-selection.md`, `include/simdjson/base.h`
  (`SIMDJSON_PADDING`), `include/simdjson/builtin/base.h`.
- NATS documentation, "Client Protocol" (MSG, HMSG, PING/PONG, +OK/-ERR, INFO `max_payload`) and
  "Configuring NATS Server" (`max_control_line` 4KB); nats-server `server/const.go`
  (`MAX_CONTROL_LINE_SIZE = 4096`); nats.c 3.15.0 `src/parser.c`.
- PEGTL 4.0.2: `README.md`, `doc/Changelog.md`, `doc/Installing-and-Using.md`.
- ANTLR 4.13.2: `doc/cpp-target.md`. tree-sitter 0.27.2: `README.md`.
- LLVM documentation, "ORC Design and Implementation".
- cppreference: `std::from_chars`, `std::string_view`.
