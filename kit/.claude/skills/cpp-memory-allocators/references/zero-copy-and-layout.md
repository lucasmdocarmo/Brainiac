# Zero-copy and data layout

Not copying bytes that do not need to move, and laying out the bytes that stay so the hot loop touches
as few cache lines as possible. This file covers the language tools (`std::span`, `std::string_view`,
`std::bit_cast`, `[[no_unique_address]]`), the layout decisions (padding, hot and cold fields, array of
structures against structure of arrays) and the basic system calls (`readv`/`writev`, `mmap`,
`sendfile`, `splice`). Sockets, kernel bypass and wire codecs belong to the networking material; cache
mechanics in depth are in `.claude/skills/low-latency-hpc-engineering/references/memory-and-cache.md`.

Checked on 2026-11-26. The first two programs were compiled and run on GCC 16.2, Clang 23.1 (libstdc++
15 and libc++ 23) and MSVC 19.51, and under ASan and UBSan on GCC and Clang. The third uses Linux
interfaces: it was compiled and run on GCC and Clang, and on MSVC only its empty fallback is built.

## 1. Views: refer to bytes, do not copy them

| Type | Standard | Holds | Rule |
|---|---|---|---|
| `std::string_view` | C++17 | pointer and length, read-only characters | not null-terminated; never pass `data()` to a C-string API |
| `std::span<T>` | C++20 | pointer and length (the length is part of the type for `span<T, N>`) | `operator[]` is unchecked before C++26's `at()`; check lengths yourself |
| `std::span<const std::byte>` | C++20 | the vocabulary type for a buffer of raw bytes | `std::as_bytes(span)` converts a typed span |

- **A view does not own.** The buffer must outlive the view and must not be reallocated or reused
  while the view is in use. A view into a ring buffer or a receive buffer is valid only until the
  slot is recycled: say so in the function's contract, and copy at the point where the data must
  live longer.
- **Parsing in place.** Return views into the input for variable-length fields and read fixed-width
  fields with `std::memcpy`. A cast of the buffer pointer to `const Header*` is undefined behaviour
  (no object of that type lives there, and the address may be misaligned); the lifetime rules are in
  `references/writing-allocators.md`, section 6.
- **Every length from the wire is checked before it is used**, with the subtraction written so it
  cannot wrap (`input.size() - fixed < symbol_bytes`, after `input.size() >= fixed` is known).
- **`std::bit_cast<To>(from)`** (C++20; libstdc++ 11, libc++ 14, MSVC 19.27) produces a value of
  another type from the same bits. Both types must be trivially copyable and of equal size. It copies
  a value; it does not make a pointer to one type usable as a pointer to another.
- **Endianness.** `std::endian::native` (C++20) says which order the machine uses;
  `std::byteswap` (C++23) reverses an integer. Wire formats are a fixed order: convert at the
  boundary, in one place.
- **Moving is the zero-copy of ownership.** Passing a `std::vector` or a `std::unique_ptr` through a
  queue with `std::move` transfers the buffer; the bytes stay where they are.

```cpp
// C++20
// Parsing a binary frame in place: the result refers to the input buffer through span and
// string_view, fixed-width fields are read with memcpy, and nothing is allocated.
#include <array>
#include <bit>
#include <cassert>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <optional>
#include <span>
#include <string_view>

// Reads a little-endian integer from bytes at any alignment. A cast of the byte pointer to
// std::uint32_t* would be undefined behaviour (no such object lives there, and the address
// may be misaligned); memcpy of a fixed size compiles to a single load.
template <class Integer>
[[nodiscard]] Integer load_little_endian(std::span<const std::byte> bytes) noexcept {
    Integer value{};
    std::memcpy(&value, bytes.data(), sizeof(value));
    if constexpr (std::endian::native == std::endian::big) {
        auto raw = std::bit_cast<std::array<std::byte, sizeof(Integer)>>(value);
        for (std::size_t i = 0; i < raw.size() / 2; ++i) {
            const std::byte low = raw[i];
            raw[i] = raw[raw.size() - 1 - i];
            raw[raw.size() - 1 - i] = low;
        }
        value = std::bit_cast<Integer>(raw);
    }
    return value;
}

struct Frame {
    std::uint32_t sequence = 0;
    double price = 0.0;
    std::string_view symbol;               // points into the input
    std::span<const std::byte> payload;    // points into the input
};

// Layout: u32 sequence | u64 price bits | u8 symbol length | symbol | payload (the rest).
// The caller keeps `input` alive and unchanged for as long as the Frame is used.
[[nodiscard]] std::optional<Frame> parse(std::span<const std::byte> input) noexcept {
    constexpr std::size_t fixed = 4 + 8 + 1;
    if (input.size() < fixed) {
        return std::nullopt;
    }
    Frame frame;
    frame.sequence = load_little_endian<std::uint32_t>(input.subspan(0, 4));
    frame.price = std::bit_cast<double>(load_little_endian<std::uint64_t>(input.subspan(4, 8)));
    const std::size_t symbol_bytes = std::to_integer<std::size_t>(input[12]);
    if (input.size() - fixed < symbol_bytes) {      // length from the wire: check before use
        return std::nullopt;
    }
    const std::span<const std::byte> symbol = input.subspan(fixed, symbol_bytes);
    // Accessing any object's bytes through a char pointer is allowed.
    frame.symbol = std::string_view(reinterpret_cast<const char*>(symbol.data()), symbol.size());
    frame.payload = input.subspan(fixed + symbol_bytes);
    return frame;
}

int main() {
    // Build a frame the same way a sender would.
    std::array<std::byte, 32> wire{};
    const std::uint32_t sequence = 9;
    const std::uint64_t price_bits = std::bit_cast<std::uint64_t>(101.25);
    const std::string_view symbol = "ESZ6";
    std::size_t at = 0;
    for (std::size_t i = 0; i < 4; ++i) { wire[at++] = static_cast<std::byte>((sequence >> (8 * i)) & 0xFF); }
    for (std::size_t i = 0; i < 8; ++i) { wire[at++] = static_cast<std::byte>((price_bits >> (8 * i)) & 0xFF); }
    wire[at++] = static_cast<std::byte>(symbol.size());
    for (const char c : symbol) { wire[at++] = static_cast<std::byte>(c); }
    wire[at++] = std::byte{0xAB};
    wire[at++] = std::byte{0xCD};

    const std::optional<Frame> frame = parse(std::span<const std::byte>(wire.data(), at));
    assert(frame.has_value());
    assert(frame->sequence == 9 && frame->price == 101.25 && frame->symbol == "ESZ6");
    assert(frame->payload.size() == 2 && frame->payload[1] == std::byte{0xCD});
    // The views point into `wire`: nothing was copied.
    assert(reinterpret_cast<const std::byte*>(frame->symbol.data()) == wire.data() + 13);

    // Truncated input and a lying length field are rejected, not read past the end.
    assert(!parse(std::span<const std::byte>(wire.data(), 5)));
    wire[12] = std::byte{200};
    assert(!parse(std::span<const std::byte>(wire.data(), at)));
}
```

## 2. Layout

The compiler does not reorder members: non-static data members are laid out in declaration order
(required for all members since C++23, P1847R4; compilers already did so). Padding is therefore decided
by the order you write.

- **Order members by alignment, largest first**, and check with `static_assert(sizeof(T) == N)`.
  A size that matters is a design decision; the assertion keeps it.
- **See the layout**: `pahole -C Type binary` (from the dwarves package) prints offsets, holes and
  cache-line boundaries from debug information; `clang++ -Xclang -fdump-record-layouts` prints it at
  compile time; `offsetof` in a `static_assert` pins one member.
- **Hot and cold fields.** Keep what the hot loop reads together and small; move what is read rarely
  (names, text, audit data) to a parallel array or behind an index. The hot array then holds more
  records per cache line.
- **Array of structures (AoS) against structure of arrays (SoA).** AoS suits code that uses every
  field of one record at a time. SoA suits a loop over one or two fields of many records: the loop
  reads only those fields, and a contiguous array of one arithmetic type is what auto-vectorisers
  handle. SoA costs one stream per field and awkward access to a whole record. Decide from the hot
  loop and confirm with `perf stat -e cache-misses,L1-dcache-load-misses` on both forms.
- **Indices in place of pointers.** A 32-bit index into an array is half the size of a pointer on a
  64-bit target and stays valid when the array is moved or mapped at another address.
- **Empty members.** An empty class used as a member takes at least one byte, then padding.
  `[[no_unique_address]]` (C++20; GCC 9, Clang 9) lets it overlap another member. MSVC accepts the
  attribute and ignores it; it implements `[[msvc::no_unique_address]]` (measured on 19.51: 8 bytes
  for `{ [[no_unique_address]] Empty e; int x; }`, where GCC and Clang give 4). Deriving from the
  empty class (the empty base optimisation) is the form that works everywhere and before C++20.
- **False sharing.** Two objects written by different threads must not share a cache line. Give each
  its own line with `alignas(64)` or `alignas(std::hardware_destructive_interference_size)` (C++17;
  64 on GCC 16.2, libc++ 23 and MSVC 19.51 for x86-64). The constant is a compile-time value and
  part of the ABI of any type that uses it; GCC warns about that use in headers. Diagnose with
  `perf c2c record` and `perf c2c report` before and after.
- **Do not over-align.** An `alignas(64)` on an element type multiplies the size of every container
  of it. Pad the few objects that threads contend on, not the data.

```cpp
// C++20
// Layout decisions checked by the compiler. The sizes hold on the x86-64 and AArch64 ABIs
// used by GCC, Clang and MSVC.
#include <cassert>
#include <cstddef>
#include <cstdint>
#include <memory>
#include <numeric>
#include <string>
#include <vector>

// 1. Member order. C++ keeps non-static data members of the same access in declaration
//    order, so the padding is yours to remove.
struct Wasteful {          // 1 + 7 padding + 8 + 4 + 4 padding = 24
    bool active;
    double price;
    std::uint32_t id;
};
struct Compact {           // 8 + 4 + 1 + 3 padding = 16
    double price;
    std::uint32_t id;
    bool active;
};
static_assert(sizeof(Wasteful) == 24 && sizeof(Compact) == 16);
static_assert(offsetof(Compact, id) == 8 && offsetof(Compact, active) == 12);

// 2. Hot and cold fields. The matching loop reads price and quantity only; the text fields
//    are read when an order is reported. Splitting them keeps four hot records per 64-byte
//    line instead of dragging the strings through the cache.
struct OrderHot {
    double price;
    std::uint32_t quantity;
    std::uint32_t cold_index;    // position of the rest in the cold array
};
struct OrderCold {
    std::string client;
    std::string note;
};
static_assert(sizeof(OrderHot) == 16);

// 3. Array of structures against structure of arrays. Summing one field of the AoS form
//    reads every byte of every record; the SoA form reads only that field, and the loop
//    over a contiguous array of one arithmetic type is the shape auto-vectorisers handle.
struct Particle {
    float x, y, z;
    float mass;
};
struct Particles {
    std::vector<float> x, y, z;
    std::vector<float> mass;
};

float total_mass(const std::vector<Particle>& particles) noexcept {
    float sum = 0.0F;
    for (const Particle& particle : particles) { sum += particle.mass; }
    return sum;
}
float total_mass(const Particles& particles) noexcept {
    return std::accumulate(particles.mass.begin(), particles.mass.end(), 0.0F);
}

// 4. An empty member takes at least one byte, plus padding. [[no_unique_address]] (C++20)
//    lets it share an address with another member. MSVC ignores the standard spelling and
//    needs its own.
#if defined(_MSC_VER) && !defined(__clang__)
#define NO_UNIQUE_ADDRESS [[msvc::no_unique_address]]
#else
#define NO_UNIQUE_ADDRESS [[no_unique_address]]
#endif

template <class T, class Allocator = std::allocator<T>>
struct PlainBuffer {
    T* first;
    std::size_t count;
    Allocator allocator;
};
template <class T, class Allocator = std::allocator<T>>
struct SlimBuffer {
    T* first;
    std::size_t count;
    NO_UNIQUE_ADDRESS Allocator allocator;
};
static_assert(sizeof(PlainBuffer<int>) == 24 && sizeof(SlimBuffer<int>) == 16);

int main() {
    std::vector<Particle> records(1000, Particle{0.0F, 0.0F, 0.0F, 2.0F});
    Particles columns;
    columns.mass.assign(1000, 2.0F);
    assert(total_mass(records) == 2000.0F && total_mass(columns) == 2000.0F);

    std::vector<OrderHot> hot{{101.5, 300, 0}};
    std::vector<OrderCold> cold{{"client-17", "resting"}};
    assert(cold[hot[0].cold_index].client == "client-17");
}
```

## 3. System calls that avoid a copy

All Linux; behaviour from the man pages.

| Call | What it avoids | Notes |
|---|---|---|
| `writev(fd, iov, n)` / `readv` | building one contiguous buffer from a header and a payload | one system call; the transfer is atomic with respect to other writers and readers of the same file description. The number of elements is limited by `IOV_MAX` |
| `mmap` of a file | a `read` into a user buffer | the pages are the page cache; the first access to each page can fault and block on disk, so pre-fault (`MAP_POPULATE`, `MADV_POPULATE_READ`) before a critical path. An access beyond the end of the file raises `SIGBUS`: a file that another process truncates turns a read into a signal |
| `sendfile(out, in, &offset, count)` | bringing file data into user space on the way to a socket | `in` must support `mmap`-like operations (not a socket); since Linux 2.6.33 `out` can be any file. The file content must not change until the receiver has consumed it |
| `splice(in, off_in, out, off_out, len, flags)` | copying between kernel and user space when moving data between two descriptors | one of the two must be a pipe. `SPLICE_F_MOVE` is a no-op since Linux 2.6.21 |
| `vmsplice` | copying user memory into a pipe | the user pages are mapped into the pipe: they must not be modified until consumed |

- These calls avoid copies; they do not avoid system calls. On a path with a latency bound, the
  system call is itself a cost to measure (`strace -f -c` for counts).
- "Zero-copy" send from user memory (`MSG_ZEROCOPY`), `io_uring` and kernel-bypass stacks are outside
  this skill.

```cpp
// C++20
// Linux: three ways to move bytes without an intermediate copy in user space.
#include <cassert>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <string_view>

#if defined(__linux__)
#include <sys/mman.h>
#include <sys/sendfile.h>
#include <sys/types.h>
#include <sys/uio.h>
#include <unistd.h>

struct FrameHeader {
    std::uint32_t length;
    std::uint32_t sequence;
};

// System calls are checked here, never inside assert: with NDEBUG defined, an assert and the
// call written inside it are both compiled out.
void require(bool ok, const char* what) {
    if (!ok) {
        std::perror(what);
        std::exit(1);
    }
}

int main() {
    int channel[2] = {-1, -1};
    require(pipe(channel) == 0, "pipe");

    // 1. Gather write: the header and the payload live in different places and leave in one
    //    system call. No buffer is built to join them.
    const std::string_view payload = "limit order, 300 @ 101.5";
    FrameHeader header{static_cast<std::uint32_t>(payload.size()), 7};
    const iovec out[2] = {
        {&header, sizeof(header)},
        {const_cast<char*>(payload.data()), payload.size()},   // iov_base is void*: writev does not write to it
    };
    const ssize_t written = writev(channel[1], out, 2);
    require(written == static_cast<ssize_t>(sizeof(header) + payload.size()), "writev");

    //    Scatter read: the same bytes arrive directly in a header object and a payload buffer.
    FrameHeader received{};
    char body[64] = {};
    const iovec in[2] = {{&received, sizeof(received)}, {body, sizeof(body)}};
    const ssize_t read_bytes = readv(channel[0], in, 2);
    require(read_bytes == written, "readv");
    assert(received.sequence == 7 && std::string_view(body, received.length) == payload);

    // 2. Map a file and read it in place. The view points into the page cache: no read()
    //    into a buffer of ours. (memfd_create gives an anonymous file; a real file works the same.)
    const int file = memfd_create("snapshot", 0);
    require(file >= 0, "memfd_create");
    const std::string_view content = "reference data loaded once and read many times";
    require(write(file, content.data(), content.size()) == static_cast<ssize_t>(content.size()), "write");
    void* const mapping = mmap(nullptr, content.size(), PROT_READ, MAP_PRIVATE, file, 0);
    require(mapping != MAP_FAILED, "mmap");
    const std::string_view mapped(static_cast<const char*>(mapping), content.size());
    assert(mapped == content);

    // 3. sendfile: the kernel moves bytes from a file to another descriptor (a socket in a
    //    real server) without bringing them into user space.
    off_t offset = 0;
    const ssize_t sent = sendfile(channel[1], file, &offset, content.size());
    require(sent == static_cast<ssize_t>(content.size()) && offset == sent, "sendfile");
    char echoed[64] = {};
    require(read(channel[0], echoed, sizeof(echoed)) == sent, "read");
    assert(std::string_view(echoed, static_cast<std::size_t>(sent)) == content);

    require(munmap(mapping, content.size()) == 0, "munmap");
    require(close(file) == 0 && close(channel[0]) == 0 && close(channel[1]) == 0, "close");
}
#else
int main() {}   // readv, writev, sendfile and memfd_create as used here are Linux interfaces
#endif
```

## 4. What to state in a design

- The number of times each payload byte is written between arrival and departure, and where. One
  write (into the receive buffer) and zero copies is the target; each copy needs a reason.
- The copy cost in numbers: messages per second times bytes per message is the memory traffic each
  copy adds. State the arithmetic and measure it; do not quote a speed-up.
- Who owns each buffer and until when each view into it is valid.
- The size and alignment of each hot record, as `static_assert`s.

## Sources

Retrieved 2026-11-26.

- cppreference, `https://en.cppreference.com/w/cpp/`: `container/span`, `string/basic_string_view`,
  `numeric/bit_cast`, `language/attributes/no_unique_address`, `language/ebo`, `language/object`,
  `compiler_support/17`, `compiler_support/20`, `compiler_support/23` (P1847R4).
- Linux man-pages, `https://man7.org/linux/man-pages/`: `man2/readv.2.html`, `man2/sendfile.2.html`,
  `man2/splice.2.html`, `man2/vmsplice.2.html`, `man2/mmap.2.html`, `man2/madvise.2.html`.
