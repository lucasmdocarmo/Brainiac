# API design, compilation firewalls, ABI and module boundaries

How to draw the edges of a component so that callers find it easy to use correctly, builds stay
fast, and a shared library can be upgraded without rebuilding its users when that was promised.
The table of changes that break an ABI, the libstdc++ dual ABI and the calling conventions are in
`.claude/skills/cpp-computer-architecture/references/abi-and-calling-conventions.md`; symbol
visibility as CMake properties is in
`.claude/skills/cpp-build-tooling/references/warnings-hardening-sanitizers.md`. This file is the
design side: what to put in the interface, and what each boundary technique costs.

## Contents

1. API design rules
2. Compilation firewalls: PIMPL and its cost
3. PIMPL without the allocation, and what it fixes in the ABI
4. Promising an ABI: visibility, versions, ownership across the boundary
5. A C facade over C++
6. Module and library boundaries
7. Review questions
8. Sources

## 1. API design rules

Each rule removes a way to call the function wrongly, or a cost the caller cannot see.

- **Types carry the meaning.** Two parameters of the same primitive type invite swapped arguments;
  strong types make that a compile error at no run-time cost
  (`values-and-interfaces.md`, section 2). Replace `bool` parameters with an `enum class`: a call
  reads `send(order, Urgency::immediate)`, not `send(order, true)`.
- **Ownership is in the signature** (I.11, "Never transfer ownership by a raw pointer (`T*`) or
  reference (`T&`)"). `std::unique_ptr<T>` by value takes ownership; `T&`, `const T&` and `T*`
  borrow; `std::span<const T>` and `std::string_view` borrow a sequence. A function that keeps what
  it was given says so in its name or type, never only in a comment.
- **Results that must be checked are `[[nodiscard]]`** (C++17; C++20 adds a reason string). The
  error strategy of the layer decides the result type (`error-strategy.md`).
- **Construction establishes the invariant.** Constructors that take one argument are `explicit`;
  an object that cannot be valid after construction gets a factory that returns a result type.
- **State the contract the signature cannot**: preconditions, whether the function allocates,
  blocks or throws, its complexity, and its thread-safety (safe to call concurrently, safe only with
  external synchronisation, or immutable after construction). Per.7 ("Design to enable
  optimization") asks for interfaces that pass enough information for the implementation to be
  fast; the cost belongs to the interface as much as the types do.
- **Batch at the boundary.** An interface crossed per element (`on_order(const Order&)` called a
  million times through a virtual call or a library boundary) pays the crossing per element;
  `on_orders(std::span<const Order>)` pays it once per batch and lets the implementation loop over
  contiguous memory.
- **No hidden allocation on paths callers will use in a loop.** Take an output buffer
  (`std::span<std::byte>` with a returned size), or accept an allocator, instead of returning a new
  `std::string` or `std::vector` per call.
- **Preconditions: document them, check them at the trust boundary, assert them inside.** Contracts
  (`pre`, `post`, `contract_assert`) are in the C++26 draft and implemented by GCC 16 only
  (cppreference compiler-support table, checked 2026-11-30), so portable code keeps assertions and
  explicit checks for now (`.claude/skills/cpp-standards/SKILL.md`).
- **Keep the surface small.** Every public name, inline function and template in a header is
  something you cannot change without recompiling, and in a shared library without breaking callers
  (section 4).

## 2. Compilation firewalls: PIMPL and its cost

The public class holds a pointer to a private implementation, so the header names none of the
implementation's types. Changing the implementation recompiles one file instead of every client,
and in a shared library the class's size and layout stop being part of the ABI (I.27, "For stable
library ABI, consider the Pimpl idiom").

```cpp
// C++17
// One file stands for three here: the header part (what clients see), the source part (only the
// library sees Impl), and a client. In a real library the first part is session.h.
#include <cassert>
#include <memory>
#include <string>
#include <string_view>
#include <vector>

// ---- session.h ----
class Session {
public:
    explicit Session(std::string_view venue);
    ~Session();                                  // defined where Impl is complete
    Session(Session&&) noexcept;                 // likewise
    Session& operator=(Session&&) noexcept;
    Session(const Session&) = delete;            // copying would need a deep copy of Impl
    Session& operator=(const Session&) = delete;

    void send(std::string_view msg);
    [[nodiscard]] std::size_t sent() const noexcept;
    [[nodiscard]] bool valid() const noexcept { return impl_ != nullptr; }  // false after a move

private:
    struct Impl;                                 // layout hidden from clients
    std::unique_ptr<Impl> impl_;
};

// ---- session.cpp ----
struct Session::Impl {
    std::string venue;
    std::vector<std::string> outbox;  // can change without recompiling any client
};

Session::Session(std::string_view venue) : impl_(std::make_unique<Impl>(Impl{std::string(venue), {}})) {}
Session::~Session() = default;
Session::Session(Session&&) noexcept = default;
Session& Session::operator=(Session&&) noexcept = default;

void Session::send(std::string_view msg) { impl_->outbox.emplace_back(msg); }
std::size_t Session::sent() const noexcept { return impl_ ? impl_->outbox.size() : 0; }

// ---- client.cpp ----
int main() {
    Session a{"XNAS"};
    a.send("logon");
    Session b = std::move(a);
    assert(b.sent() == 1);
    assert(!a.valid() && a.sent() == 0);  // moved-from: impl_ is null, so members must check
}
```

The rules this encodes:

- **Declare the destructor and the move operations in the header and define them after `Impl`.**
  With the destructor left implicit, the client's translation unit instantiates
  `std::default_delete<Impl>` on an incomplete type; GCC 16.2, Clang 23.1 and MSVC 19.51 all reject
  it (`invalid application of 'sizeof' to incomplete type`, MSVC C2027). *Effective Modern C++*,
  Item 22, explains the same mechanism.
- **Declaring a destructor removes the implicit move operations**, so they must be declared too, or
  the class silently becomes copy-only (here: neither copyable nor movable).
- **A moved-from object has a null `impl_`.** `std::unique_ptr`'s move leaves the source empty. Either
  every member checks (`sent()` above), or the documentation says that only assignment and
  destruction are allowed after a move. `send()` here dereferences without checking: calling it on a
  moved-from `Session` is undefined behaviour.
- **Copying needs a deep copy written by hand** (`std::make_unique<Impl>(*other.impl_)`), or none.

What it costs, so that it stays off the hot path:

| Cost | Where it shows |
|---|---|
| one heap allocation per object, and a free at destruction | construction and destruction; a counting `operator new` in a test (`.claude/skills/cpp-memory-allocators/SKILL.md`) |
| one pointer load per member access, and the data is elsewhere in memory | every call; cache misses in `perf stat -d` when many objects are touched |
| no inlining of member functions into callers (their bodies are in the `.cpp`) | assembly of the caller shows a `call`; LTO can recover it inside one binary, never across a shared-library boundary |

Use PIMPL at an ABI edge, on classes whose headers would otherwise pull in heavy or unstable
dependencies, and on objects created rarely. Do not use it for value types that live in arrays on
a hot path.

## 3. PIMPL without the allocation, and what it fixes in the ABI

When the allocation is the problem but the dependency isolation is wanted, the implementation can
be built inside a buffer in the object. The header then commits to a size and an alignment.

```cpp
// C++17
#include <cassert>
#include <cstddef>
#include <cstdint>
#include <new>

// ---- quoter.h ----
// Implementation hidden, but stored inside the object: no allocation, no pointer to follow.
// The price: the capacity and alignment below are part of the ABI. Outgrowing them means
// changing this header, which is an ABI break for every client.
class Quoter {
public:
    Quoter() noexcept;
    ~Quoter();
    Quoter(const Quoter&) = delete;
    Quoter& operator=(const Quoter&) = delete;

    void on_trade(std::int64_t price) noexcept;
    [[nodiscard]] std::int64_t last() const noexcept;

private:
    struct Impl;
    static constexpr std::size_t capacity = 64;
    static constexpr std::size_t alignment = alignof(std::int64_t);
    Impl& impl() noexcept;
    const Impl& impl() const noexcept;
    alignas(alignment) std::byte storage_[capacity];
};

// ---- quoter.cpp ----
struct Quoter::Impl {
    std::int64_t last = 0;
    std::int64_t count = 0;
};
Quoter::Quoter() noexcept {
    // Checked inside a member, where Impl is accessible and complete.
    static_assert(sizeof(Impl) <= capacity && alignof(Impl) <= alignment,
                  "Impl outgrew the storage reserved in quoter.h");
    ::new (static_cast<void*>(storage_)) Impl{};
}
Quoter::~Quoter() { impl().~Impl(); }
// launder: the storage array is not the Impl object; this yields a pointer to the object
// that placement new created there.
Quoter::Impl& Quoter::impl() noexcept { return *std::launder(reinterpret_cast<Impl*>(storage_)); }
const Quoter::Impl& Quoter::impl() const noexcept {
    return *std::launder(reinterpret_cast<const Impl*>(storage_));
}
void Quoter::on_trade(std::int64_t price) noexcept {
    impl().last = price;
    ++impl().count;
}
std::int64_t Quoter::last() const noexcept { return impl().last; }

// ---- client.cpp ----
int main() {
    Quoter q;
    q.on_trade(10'050);
    assert(q.last() == 10'050);
    static_assert(sizeof(Quoter) == 64);
}
```

Trade-off in one line: the build-time firewall stays, the allocation and the pointer chase go, and
the ABI promise becomes "at most 64 bytes, aligned to 8". Reserve some room when the class crosses a
shared-library boundary; inside one build, size it exactly. Copy and move must be written by hand
(placement-construct from the other object's `Impl`). The `std::launder` call (C++17) is needed
because the pointer to the byte array does not point to the `Impl` object; storing the pointer that
placement `new` returned avoids the cast at the price of 8 more bytes.

## 4. Promising an ABI: visibility, versions, ownership across the boundary

First decide whether to promise one. Code built in one repository, at one time, with one set of
flags needs no ABI: link it statically or ship the binaries together, and let templates and inline
functions do their work. The promise is for shared libraries that other people's binaries load
without rebuilding.

When the promise is made:

- **Export only the interface.** Build with `-fvisibility=hidden` and mark the public functions.
  The GCC manual says hidden default visibility can substantially improve link and load times of
  shared objects, produce better code and prevent symbol clashes, and strongly recommends it for
  shared objects that are distributed. `-fvisibility-inlines-hidden` removes inline member
  functions from the export table, which the manual describes as having a large effect on load and
  link times for template-heavy libraries. CMake: `CXX_VISIBILITY_PRESET hidden`,
  `VISIBILITY_INLINES_HIDDEN ON`, and `generate_export_header()` to write the macro.
- **An exception type thrown across a shared-object boundary needs default visibility** (GCC
  manual, `-fvisibility`): otherwise the two sides have different `type_info` objects and the
  `catch` does not match. Better: no exceptions across the boundary at all (section 5).
- **On Windows, export functions, not classes.** Microsoft's documentation for warning C4251 says
  that marking a whole class `__declspec(dllexport)` is "almost always not the right choice", and
  shows exporting the member functions instead.
- **Memory is freed by the module that allocated it.** Each copy of the C runtime has its own heap;
  memory allocated in one DLL and freed by a client that uses a different CRT copy corrupts the heap
  (Microsoft, "Potential errors passing CRT objects across DLL boundaries"). Provide a destroy
  function next to every create function.
- **Standard-library types in the interface** tie both sides to the same standard library, the same
  `_GLIBCXX_USE_CXX11_ABI` and the same layout-affecting flags
  (`.claude/skills/cpp-computer-architecture/references/abi-and-calling-conventions.md`, sections
  5 and 6).
- **Version the soname.** Increment `SOVERSION` (CMake) on every ABI break; CMake's documentation
  suggests keeping it equal to the major `VERSION` so that a breaking change increments both.
- **Make a layout change a link error with an inline namespace.** The version becomes part of
  every mangled name, so an old object file cannot link against the new definition:

```cpp
// C++17
#include <cassert>
#include <cstdint>

// ---- export macro: one spelling per toolchain; CMake's generate_export_header writes the same ----
#if defined(_WIN32)
#  if defined(FEED_BUILDING_LIBRARY)
#    define FEED_API __declspec(dllexport)
#  elif defined(FEED_SHARED)
#    define FEED_API __declspec(dllimport)
#  else
#    define FEED_API  // static library
#  endif
#else
#  define FEED_API __attribute__((visibility("default")))  // the rest is hidden by -fvisibility=hidden
#endif

// ---- versioned namespace: the version is part of every mangled name ----
namespace feed {
inline namespace v2 {  // v1 objects had a 16-byte Quote; mixing them is now a link error

struct Quote {
    std::int64_t bid;
    std::int64_t ask;
    std::uint64_t seq;  // added in v2: changes the size, so the namespace changed with it
};

FEED_API std::int64_t mid(const Quote& q) noexcept;

}  // namespace v2
}  // namespace feed

// ---- library source ----
namespace feed {
inline namespace v2 {  // reopened as inline every time (Clang warns otherwise)
std::int64_t mid(const Quote& q) noexcept { return (q.bid + q.ask) / 2; }
}  // namespace v2
}  // namespace feed

// ---- client: writes feed::mid and feed::Quote; links against feed::v2::mid ----
int main() {
    const feed::Quote q{100, 102, 1};
    assert(feed::mid(q) == 101);
    static_assert(sizeof(feed::Quote) == 24);
}
```

The same trick catches a class whose layout depends on `NDEBUG` (debug-only members): put it in an
inline namespace chosen by `NDEBUG`, and a release object linked with a debug library fails at link
time instead of corrupting memory at run time. Clang 23.1 diagnoses reopening an inline namespace
without `inline` (`-Winline-namespace-reopened-noninline`, an error under `-Werror`); GCC 16.2 and
MSVC 19.51 accept it silently, so always write `inline` when reopening.

- **Evolve virtual interfaces by adding interfaces.** Adding a virtual function shifts vtable slots
  for every class derived outside the library. Add `class SessionV2 : public Session` with the new
  functions, and let callers ask for it (a query function returning `SessionV2*` or null).
- **Check it mechanically.** Compare the exported symbols and the ABI of each release with the
  previous one (`abidiff` from libabigail, as the baseline and the architecture skill describe), and
  list the exports with `nm -D --defined-only libfeed.so` (not executed here).

The hot-path consequence: a call into a shared library cannot be inlined, and on ELF it goes through
the PLT unless the build says otherwise (`-fno-plt`, and `-fno-semantic-interposition` for calls
inside the library: `.claude/skills/cpp-compilers-codegen/references/binaries-and-linking.md`). Put
the boundary where calls are rare (per session, per batch), and keep the per-message loop entirely
on one side of it.

## 5. A C facade over C++

The most stable boundary is C: one name per function, no overloading, no exceptions, no layouts the
caller can depend on (I.26, "If you want a cross-compiler ABI, use a C-style subset"). The
implementation behind it stays C++.

```cpp
// C++17
// ---- fh_api.h: C-compatible, the only header shipped with the shared library ----
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct fh_session fh_session;  // opaque: callers never see the layout

typedef enum fh_status {
    FH_OK = 0,
    FH_INVALID_ARGUMENT = 1,
    FH_OUT_OF_MEMORY = 2,
    FH_INTERNAL = 3
} fh_status;

#define FH_API_VERSION 2u
uint32_t fh_api_version(void);

// Out-parameter for the handle: the return value is always the status.
fh_status fh_open(const char* venue, fh_session** out);
fh_status fh_send(fh_session* s, const uint8_t* data, size_t len);
size_t fh_sent_bytes(const fh_session* s);
void fh_close(fh_session* s);  // accepts NULL, like free()

#ifdef __cplusplus
}
#endif

// ---- fh_api.cpp: C++ behind the wall ----
#include <exception>
#include <new>
#include <string>
#include <vector>

struct fh_session {  // the C++ object; only this file knows its layout
    std::string venue;
    std::vector<uint8_t> buffer;
};

// No exception may cross the C boundary: each entry point catches everything.
extern "C" uint32_t fh_api_version(void) { return FH_API_VERSION; }

extern "C" fh_status fh_open(const char* venue, fh_session** out) {
    if (venue == nullptr || out == nullptr) return FH_INVALID_ARGUMENT;
    *out = nullptr;
    try {
        *out = new fh_session{venue, {}};  // allocated and freed on the library side only
        return FH_OK;
    } catch (const std::bad_alloc&) {
        return FH_OUT_OF_MEMORY;
    } catch (...) {
        return FH_INTERNAL;
    }
}

extern "C" fh_status fh_send(fh_session* s, const uint8_t* data, size_t len) {
    if (s == nullptr || (data == nullptr && len != 0)) return FH_INVALID_ARGUMENT;
    try {
        s->buffer.insert(s->buffer.end(), data, data + len);
        return FH_OK;
    } catch (const std::bad_alloc&) {
        return FH_OUT_OF_MEMORY;
    } catch (...) {
        return FH_INTERNAL;
    }
}

extern "C" size_t fh_sent_bytes(const fh_session* s) { return s ? s->buffer.size() : 0; }

extern "C" void fh_close(fh_session* s) { delete s; }

// ---- a client that uses only the C interface: every status is checked, in every build ----
#include <cstdio>

int main() {
    if (fh_api_version() != FH_API_VERSION) return 1;  // built against another major version
    fh_session* s = nullptr;
    if (fh_open("XNAS", &s) != FH_OK) return 1;
    const uint8_t msg[] = {1, 2, 3};
    const fh_status sent = fh_send(s, msg, sizeof msg);
    const fh_status refused = fh_send(s, nullptr, 4);  // invalid: no data for a non-zero length
    const size_t bytes = fh_sent_bytes(s);
    fh_close(s);
    fh_close(nullptr);
    std::printf("send %d, null send %d, bytes %zu\n", static_cast<int>(sent), static_cast<int>(refused), bytes);
    return sent == FH_OK && refused == FH_INVALID_ARGUMENT && bytes == 3 ? 0 : 1;
}
```

The header part was also compiled as C11 with GCC 16.2 (`-std=c11 -Wall -Wextra -Wpedantic
-Werror`), which is the test that it really is C.

Design points:

- **A named opaque struct, not `void*`.** `typedef struct fh_session fh_session;` gives each handle
  type its own C type, so passing the wrong handle is a compile error.
- **`new (std::nothrow)` is not enough.** It makes only the allocation non-throwing; a constructor
  that throws (here the `std::string` copy) still throws. Catch in every entry point.
- **Status out, data through out-parameters**, and one status enum for the whole library. Add
  values; never renumber them.
- **Destroy accepts null**, like `free`, so callers can clean up unconditionally.
- **Room to grow**: a version query, and for structs passed in, a leading `size` field the library
  checks, so a newer library can accept an older caller's smaller struct.

## 6. Module and library boundaries

C++20 named modules change what a boundary hides at build time:

- **Macros do not cross an `import` of a named module** (Microsoft Learn, "Overview of modules in
  C++"); header units (`import <header>;`) do make their macros visible (cppreference, Modules).
- **Only exported declarations are visible to importers**, so implementation details no longer need
  `detail` namespaces that callers can still reach.
- **`module;` begins the global module fragment**, which may contain only preprocessing directives
  (`#include` of headers that cannot be imported); declarations there belong to the global module,
  not to the named module. **`module :private;`** begins the private module fragment, whose contents
  importers cannot reach; a module that has one must be a single translation unit.
- **Partitions** (`export module M:part;`, `export import :part;`) split a large interface over
  several files without exposing the split to importers.

What modules do not change: they are not an ABI boundary. Clang's documentation describes a built
module interface (BMI) as a cache that must be consistent with how its users compile (the language
dialect options must match, and Clang does not yet reject inconsistent macro definitions such as
`NDEBUG`), and says BMIs are compiled into object files rather than shipped in archives. A library
that offers modules to its users ships the module interface sources and builds the BMIs with the
user's compiler. Compiler and CMake support is in
`.claude/skills/cpp-build-tooling/references/build-speed-and-modules.md`. No module example is
published here: a named module needs a multi-file build that the compile service used for this skill
does not provide.

Library-level structure is physical design: levelised libraries without cycles, a domain library
with no third-party dependencies, adapters at the edge
(`.claude/skills/advanced-cpp-engineering/references/architecture-patterns.md`, "Physical design
and build architecture").

## 7. Review questions

- Can a caller swap two arguments, pass `true` for an unclear flag, or forget to check a result,
  and still compile?
- Does every signature say who owns what? Does any public function allocate per call where callers
  will loop?
- For a PIMPL class: are the destructor and move operations defined after `Impl`? What do member
  functions do on a moved-from object? Is the class on a hot path?
- Is an ABI promised? If yes: hidden visibility with an export macro, no exceptions or
  standard-library types across the boundary, create and destroy on the same side, a soname bumped on
  breaks, an inline namespace or interface version for layout changes, and an ABI comparison in CI?
- Does any C entry point let an exception escape?
- Is the per-message loop on one side of every shared-library or virtual boundary?

## 8. Sources

Checked on 2026-11-30:

- GCC manual (gcc.gnu.org/onlinedocs): Code Gen Options (`-fvisibility`, including the exception
  `type_info` note), C++ Dialect Options (`-fvisibility-inlines-hidden`), Optimize Options
  (`-fsemantic-interposition`).
- Microsoft Learn: "Compiler Warning (level 2) C4251"; "Potential errors passing CRT objects across
  DLL boundaries"; "Overview of modules in C++" (macros are not exported).
- CMake 4.5.1 documentation: `GenerateExportHeader`, `SOVERSION`.
- cppreference: Modules (global and private module fragments, partitions, header units);
  `std::unique_ptr`; `std::launder`; C++26 compiler support (contracts).
- Clang documentation: "Standard C++ Modules" (consistency requirements, BMIs in libraries).
- C++ Core Guidelines: I.11, I.26, I.27, Per.7.
- Every example was compiled with warnings as errors on GCC 16.2, Clang 23.1 (libstdc++ and libc++)
  and MSVC 19.51, and run, also under AddressSanitizer and UndefinedBehaviorSanitizer; the PIMPL
  incomplete-type error was reproduced on the three compilers; the C header was compiled as C11.
- Book consulted for topics: *Effective Modern C++* (Item 22). Its statements used here were
  checked against the compilers.
