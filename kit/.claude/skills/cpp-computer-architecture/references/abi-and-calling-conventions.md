# ABI and calling conventions

Where arguments and results travel on the four ABIs a C++ engineer meets (System V AMD64, Microsoft
x64, AArch64 AAPCS64, RISC-V), which C++ types go in registers and which go through memory, how
names are mangled, and what keeps a C++ binary interface stable.

Checked on 2026-11-26 against the documents listed at the end. Two limits to state first. The
current System V AMD64 psABI draft on gitlab.com refused automated download, so its rules were read
in draft 0.99 (the copy published by the Linux Foundation) and cross-checked against the compilers'
output; Agner Fog's *Calling conventions* was used as a second reference. Every claim about what a
compiler does is taken from assembly produced on 2026-11-26 by GCC 16.2 (x86-64, AArch64, RV64),
Clang 23.1 and MSVC 19.51 at `-O2` or `/O2`. Both programs compile without warnings on the three
x86-64 compilers and run.

## 1. Why this matters on a hot path

A function call that is not inlined obeys the ABI. The ABI decides whether an argument arrives in a
register (free), or is written to memory by the caller and read back by the callee (a store and a
load, with store-forwarding latency: `references/memory-hierarchy.md`, section 6), or is replaced
by a pointer to a temporary (the same, plus an indirection). Inlining removes the question, so the
ABI matters exactly at the boundaries that cannot be inlined: virtual calls, calls through pointers,
calls across shared libraries, callbacks, and anything too large to inline.

## 2. The four conventions side by side

| | System V AMD64 (Linux, BSD, macOS on x86-64) | Microsoft x64 | AAPCS64 (AArch64) | RISC-V LP64D |
|---|---|---|---|---|
| Integer and pointer arguments | `rdi rsi rdx rcx r8 r9` | `rcx rdx r8 r9` | `x0` to `x7` | `a0` to `a7` |
| Floating-point arguments | `xmm0` to `xmm7`, counted separately from the integer ones | `xmm0` to `xmm3`, sharing the four positions with the integer registers | `v0` to `v7`, counted separately | `fa0` to `fa7`, counted separately |
| Return value | `rax` (and `rdx`), `xmm0` (and `xmm1`) | `rax` or `xmm0` | `x0` (and `x1`), `v0` | `a0` (and `a1`), `fa0` (and `fa1`) |
| Large result | caller passes the address as a hidden first argument (`rdi`) | hidden first argument (`rcx`); the other arguments shift one place | address in `x8`, which is not an argument register | hidden first argument (`a0`) |
| Callee-saved | `rbx rbp r12` to `r15` | `rbx rbp rdi rsi rsp r12` to `r15`, `xmm6` to `xmm15` | `x19` to `x28`, `x29` (frame pointer), `sp`; the low 64 bits of `v8` to `v15` | `sp`, `s0` to `s11`; `fs0` to `fs11` |
| Stack alignment at a call | 16 bytes (32 when a 256-bit vector is passed on the stack, in draft 0.99) | 16 bytes | 16 bytes | 16 bytes |
| Space the caller reserves | none | 32 bytes of "shadow" space above the return address, always, for the callee to store the four register arguments | none | none |
| Red zone below the stack pointer | 128 bytes that signal and interrupt handlers do not touch | none: all memory beyond `rsp` is volatile | none in AAPCS64; Apple's arm64 ABI adds a 128-byte red zone | none stated |
| Variadic call | `al` holds an upper bound on the number of vector registers used | a floating-point value is also placed in the integer register of its position | as fixed arguments; on Apple platforms every variadic argument goes on the stack | variadic floating-point values use the integer registers |
| Other reserved registers | `r10` (static chain), `r11` scratch | `r10`, `r11` scratch | `x18` is the platform register: reserved on Apple platforms, the TEB pointer on Windows; `x16`, `x17` are for veneers | `ra`, `gp`, `tp` |

Notes that matter in practice:

- **Six against four.** A function with five or six integer arguments passes them all in
  registers on System V and puts one or two on the stack on Windows.
- **Separate against shared counting.** `f(int, double, int, double)` uses `edi, xmm0, esi, xmm1`
  on System V and `ecx, xmm1, r8d, xmm3` on Windows.
- **The red zone** lets a leaf function on System V use 128 bytes of stack without moving `rsp`.
  Code that runs where interrupts use the same stack (kernels) is built with `-mno-red-zone`.
- **AArch64 keeps a frame record** (`x29`, `x30` pairs linked through the stack); the standard lets
  a platform choose how strictly, and Apple requires `x29` to address a valid frame record at all
  times.

## 3. Which C++ types travel in registers

This is the part that shapes interfaces. The rule has two layers.

**Layer 1, the C++ ABI: is the type trivial for the purposes of calls?** The Itanium C++ ABI (used
by GCC and Clang everywhere except Windows) defines a type as *non-trivial for the purposes of
calls* if it has a non-trivial copy constructor, move constructor or destructor, or if all its copy
and move constructors are deleted. Such an argument is never passed in registers: the caller makes a
temporary and passes its address; such a result is always returned through the hidden pointer. Size
does not matter: a class holding one pointer, with a destructor, goes through memory.

**Layer 2, the platform ABI: how is a trivial aggregate classified?**

| ABI | Rule for a trivially copyable aggregate |
|---|---|
| System V AMD64 | up to 16 bytes: split into two eightbytes, each classified as integer or SSE and passed in a register of that class. Larger than 16 bytes: in memory, copied onto the stack by the caller (vector types excepted) |
| Microsoft x64 | exactly 1, 2, 4 or 8 bytes: in one integer register. Any other size, including 16 bytes: by reference to a copy the caller makes. A single argument is never split across registers. Returned in `rax` only if it is 1, 2, 4 or 8 bytes and has no user-defined constructor, destructor or copy assignment operator, no private or protected non-static data members, no non-static data member of reference type, no base class and no virtual function |
| AAPCS64 | up to 16 bytes: in up to two `x` registers. Larger: by reference to a copy. A homogeneous floating-point aggregate (up to four members of one floating-point type) goes in `v` registers, one per member |
| RISC-V LP64D | up to 2 x XLEN (16 bytes on RV64): in up to two `a` registers. Larger: by reference. A struct of one or two floating-point members, or one floating-point and one integer member, uses `fa` (and `a`) registers |

The program defines one function per case; each only reads its argument, so the assembly shows
where the argument arrived.

```cpp
// C++20
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <memory>
#include <optional>
#include <span>
#include <string_view>
#include <type_traits>
#include <utility>

struct Pair64 {            // 16 bytes, trivially copyable
    std::uint64_t first;
    std::uint64_t second;
};
struct Triple64 {          // 24 bytes, trivially copyable
    std::uint64_t first;
    std::uint64_t second;
    std::uint64_t third;
};
struct Price {             // 16 bytes: one integer and one floating-point member
    std::int64_t ticks;
    double scale;
};
struct Vec4 {              // four floats: a homogeneous floating-point aggregate
    float x, y, z, w;
};
struct Tracked {           // 8 bytes, but the destructor is user-provided
    std::uint64_t value;
    ~Tracked() {}
};

// Each function only adds its members, so the assembly shows where the argument arrived.
[[nodiscard]] std::uint64_t take_pair(Pair64 p) noexcept { return p.first + p.second; }
[[nodiscard]] std::uint64_t take_triple(Triple64 t) noexcept { return t.first + t.second + t.third; }
[[nodiscard]] double take_price(Price p) noexcept { return static_cast<double>(p.ticks) * p.scale; }
[[nodiscard]] float take_vec4(Vec4 v) noexcept { return v.x + v.y + v.z + v.w; }
[[nodiscard]] std::uint64_t take_tracked(Tracked t) noexcept { return t.value; }
[[nodiscard]] std::size_t take_span(std::span<const std::byte> s) noexcept { return s.size(); }
[[nodiscard]] std::size_t take_view(std::string_view s) noexcept { return s.size(); }
[[nodiscard]] int take_unique(std::unique_ptr<int> p) noexcept { return p ? *p : 0; }
[[nodiscard]] int take_raw(const int* p) noexcept { return p != nullptr ? *p : 0; }
[[nodiscard]] int take_optional(std::optional<int> o) noexcept { return o.value_or(-1); }
[[nodiscard]] Pair64 make_pair64(std::uint64_t a, std::uint64_t b) noexcept { return {a, b}; }
[[nodiscard]] Triple64 make_triple64(std::uint64_t a, std::uint64_t b, std::uint64_t c) noexcept {
    return {a, b, c};
}

static_assert(std::is_trivially_copyable_v<Pair64> && sizeof(Pair64) == 16);
static_assert(std::is_trivially_copyable_v<Triple64> && sizeof(Triple64) == 24);
static_assert(!std::is_trivially_destructible_v<Tracked>);
static_assert(std::is_trivially_copyable_v<std::span<const std::byte>>);
static_assert(std::is_trivially_copyable_v<std::string_view>);
static_assert(!std::is_trivially_copyable_v<std::unique_ptr<int>>);

int main() {
    const int number = 7;
    const std::byte bytes[3]{};
    bool ok = take_pair({1, 2}) == 3 && take_triple({1, 2, 3}) == 6 && take_price({4, 0.5}) == 2.0;
    ok = ok && take_vec4({1.0F, 2.0F, 3.0F, 4.0F}) == 10.0F && take_tracked(Tracked{9}) == 9;
    ok = ok && take_span(bytes) == 3 && take_view("abcd") == 4 && take_raw(&number) == 7;
    ok = ok && take_unique(std::make_unique<int>(5)) == 5 && take_optional(std::nullopt) == -1;
    ok = ok && make_pair64(1, 2).second == 2 && make_triple64(1, 2, 3).third == 3;
    std::printf("checks %s\n", ok ? "passed" : "FAILED");
    return ok ? 0 : 1;
}
```

What the compilers emitted for the bodies (the registers each function reads):

| Function | GCC 16.2, System V x86-64 | MSVC 19.51, Windows x64 | GCC 16.2, AArch64 | GCC 16.2, RV64 |
|---|---|---|---|---|
| `take_pair` (16 bytes) | `lea rax, [rdi+rsi]`: two registers | `mov rax, [rcx+8]; add rax, [rcx]`: by reference | `add x0, x0, x1` | `add a0, a0, a1` |
| `take_triple` (24 bytes) | reads `[rsp+8]`, `[rsp+16]`, `[rsp+24]`: copied onto the stack | reads `[rcx]`, `[rcx+8]`, `[rcx+16]`: by reference | loads through `x0`: by reference | loads through `a0`: by reference |
| `take_price` (integer and double) | `rdi` and `xmm0` | `[rcx]` and `[rcx+8]`: by reference | `x0` and `x1` (the double arrives in an integer register) | `a0` and `fa0` |
| `take_vec4` (four floats) | `xmm0` and `xmm1`, two floats in each | by reference | `s0` to `s3`, one per member | `a0` and `a1` (more than two floating-point members) |
| `take_tracked` (8 bytes, user-provided destructor) | `mov rax, [rdi]`: by reference | `mov rax, rcx`: in the register | `ldr x0, [x0]`: by reference | `ld a0, 0(a0)`: by reference |
| `take_span`, `take_view` | two registers (`rdi`, `rsi`) | by reference (`[rcx+8]` is the size of the span) | two registers | two registers |
| `take_unique` | `mov rdx, [rdi]`: by reference | `mov rcx, [rcx]`: by reference | by reference | by reference |
| `take_raw` | `rdi` | `rcx` | `x0` | `a0` |
| `take_optional` (`optional<int>`, 8 bytes) | one register (`rdi`), tested with a shift | one register (`rcx`) | one register | one register |
| `make_pair64` (returns 16 bytes) | `rax` and `rdx` | written through the hidden pointer in `rcx` | `x0` and `x1` | `a0` and `a1` |
| `make_triple64` (returns 24 bytes) | written through `rdi` | written through `rcx` | written through `x8` | written through `a0` |

`take_tracked` shows that the two C++ ABIs differ, not only the platform ABIs: MSVC passed an
8-byte class with a user-provided destructor (and a trivial copy constructor) in `rcx`, while the
Itanium rule sends it through memory. On Windows x64 a destructor alone did not take a small class
out of the registers.

### Design consequences

- **`std::span` and `std::string_view` by value are two registers on System V, AArch64 and
  RISC-V**, the same as a pointer and a length written separately. On Windows x64 they are passed
  by reference to a caller-made copy: one extra indirection, still cheaper than building a
  `std::string`. Pass them by value on every platform; that is what
  `.claude/rules/cpp/performance.md` means by cheap-to-copy types.
- **A 16-byte value type is the largest that stays in registers** (outside Windows; on AArch64 a
  homogeneous floating-point aggregate of up to four members is the exception). A 24-byte
  struct passed by value is copied to the stack at every non-inlined call. If the callee only reads
  it, `const T&` passes one pointer; if the struct can be made 16 bytes (a 32-bit index instead of
  a pointer, a narrower enum), it travels in registers.
- **`std::unique_ptr<T>` by value is not free at an ABI boundary**: it is passed as the address of
  a temporary on all four ABIs measured here, and the caller keeps the duty to destroy the
  moved-from object. That is the price of stating the ownership transfer in the type. On a hot
  call that cannot be inlined, a raw pointer or a reference for the non-owning case is one
  register.
- **A destructor, or a user-provided copy or move constructor, moves a small class out of the
  registers** (Itanium ABI). A wrapper around an integer or a pointer that must stay as cheap as
  the thing it wraps keeps all five special members defaulted. Check with
  `static_assert(std::is_trivially_copyable_v<T>)`; add `std::is_trivially_destructible_v<T>`.
- **A mixed struct is fine on System V and RISC-V**: an integer and a double use one register of
  each kind.
- **Results follow the same rules.** A 16-byte trivial result comes back in two registers
  (outside Windows); anything larger, and anything non-trivial, is written through a pointer the
  caller supplies. Returning by value into the caller's storage is not a copy, but the caller then
  reads the fields from memory.
- **More than six integer arguments (four on Windows) go on the stack.** A hot function with eight
  parameters is a candidate for a context struct passed by reference, or for inlining.
- **Do not guess: read the assembly of the call site.** `objdump -d --no-show-raw-insn` on the
  object file, or Compiler Explorer with the project's flags.

## 4. Name mangling

Two schemes encode a C++ entity's namespace, name and parameter types into a linker symbol.

```cpp
#include <cstddef>
#include <string>
namespace feed {
struct Book {
    void add(int price, std::size_t quantity);
    [[nodiscard]] int best() const noexcept;
};
void Book::add(int, std::size_t) {}
int Book::best() const noexcept { return 0; }
template <typename T> T twice(T value) { return value + value; }
template int twice<int>(int);
std::size_t length(const std::string& text) { return text.size(); }
std::string name() { return "book"; }
extern "C" int feed_version() { return 1; }
}   // namespace feed
```

| Declaration | GCC 16.2 (libstdc++ 16), Itanium scheme | MSVC 19.51 |
|---|---|---|
| `void feed::Book::add(int, std::size_t)` | `_ZN4feed4Book3addEim` | `?add@Book@feed@@QEAAXH_K@Z` |
| `int feed::Book::best() const noexcept` | `_ZNK4feed4Book4bestEv` | `?best@Book@feed@@QEBAHXZ` |
| `int feed::twice<int>(int)` | `_ZN4feed5twiceIiEET_S1_` | `??$twice@H@feed@@YAHH@Z` |
| `std::size_t feed::length(const std::string&)` | `_ZN4feed6lengthERKNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEE` | `?length@feed@@YA_KAEBV?$basic_string@DU?$char_traits@D@std@@V?$allocator@D@2@@std@@@Z` |
| `std::string feed::name()` | `_ZN4feed4nameB5cxx11Ev` | `?name@feed@@YA?AV?$basic_string@...@std@@XZ` |
| `extern "C" int feed_version()` | `feed_version` | `feed_version` |

Reading the table:

- **Itanium** names start with `_Z`; `N...E` wraps a nested name; each component is its length
  followed by its characters (`4feed`, `4Book`); `K` marks a const member function; the parameter
  types follow (`i` int, `m` unsigned long, `v` none). The return type is encoded for function
  templates only (`twice`), not for ordinary functions.
- **The return type is not part of an ordinary function's Itanium name, the parameter types are.**
  Changing a parameter type changes the symbol, and a stale caller fails to link. Changing only the
  return type, a member's type or a class's layout changes nothing in the name: the program links
  and misbehaves. `noexcept` is not in the symbol either.
- **MSVC** names start with `?`, list the scopes innermost first, and encode the calling
  convention, the return type and the parameters. So a changed return type is a link error on
  Windows.
- **The standard library is in the name.** With libc++ the same `length` is
  `_ZN4feed6lengthERKNSt3__112basic_stringIcNS0_11char_traitsIcEENS0_9allocatorIcEEEE`: `std::__1`,
  the inline namespace of libc++. Objects built against libstdc++ and against libc++ cannot pass
  each other a `std::string`, and the linker says so.
- `extern "C"` turns mangling off: one name, no overloading, no namespaces. It is the stable
  boundary between compilers and languages.

Tools (not executed here): `c++filt` and `llvm-cxxfilt` demangle Itanium names, `nm -C` and
`objdump -C` demangle while listing; `undname` ships with MSVC. In a program,
`abi::__cxa_demangle` from `<cxxabi.h>` (GCC and Clang, Itanium targets).

## 5. The libstdc++ dual ABI

GCC 5.1 introduced new implementations of `std::string` and `std::list`, because C++11 forbids
copy-on-write strings and requires `list::size()` to be constant time. To keep old binaries
working, libstdc++ kept both: the new types live in the inline namespace `std::__cxx11` and
functions that return them carry the tag `[abi:cxx11]`. The macro `_GLIBCXX_USE_CXX11_ABI` selects
which one a translation unit sees; its default is 1 (new) unless the distribution configured GCC
otherwise, and it does not depend on `-std`.

The same source compiled twice with GCC 16.2 shows it:

| | `_GLIBCXX_USE_CXX11_ABI=1` (default) | `-D_GLIBCXX_USE_CXX11_ABI=0` |
|---|---|---|
| `feed::length(const std::string&)` | `_ZN4feed6lengthERKNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEE` | `_ZN4feed6lengthERKSs` |
| `feed::name()` | `_ZN4feed4nameB5cxx11Ev` | `_ZN4feed4nameEv` |

- **The symptom of a mismatch** is an undefined reference to a symbol containing `std::__cxx11` or
  `[abi:cxx11]`: one object was built with the other value, usually a prebuilt third-party library.
  Rebuild it, or build your code with the value it used.
- **Not every mismatch is caught.** The libstdc++ manual's own warning: a class that has a
  `std::string` member has the same mangled name under both ABIs. Two translation units that
  disagree about that class's layout link without complaint. The whole program, with its static
  libraries, uses one value.
- The old string is reference-counted and copy-on-write; its small-buffer and allocation
  behaviour differs from what `.claude/skills/cpp-memory-allocators/references/allocation-cost-and-detection.md`
  measured for the new one.

## 6. Keeping a C++ ABI stable

What the three standard libraries promise:

- **libstdc++**: one library name, `libstdc++.so.6`, since GCC 3.4, with versioned symbols. A
  program built against an older release runs with a newer library; the reverse does not hold (GCC
  manual, "ABI Policy and Guidelines"). Layout changes still happen at the edges: GCC 16 changed
  the layout of a class that has a `std::variant` as its first member and an empty base, with a
  non-trivial destructor, of the same type as one of the alternatives, in C++17 mode, with the macro
  `_GLIBCXX_USE_VARIANT_CXX17_OLD_ABI` to restore the old layout (GCC 16 release notes).
- **MSVC**: binaries built with the v140 to v145 build tools (Visual Studio 2015 to 2026) can be
  linked together, provided the linker and the redistributable are at least as new as the newest
  build tools used, and nothing was built with `/GL` or linked with `/LTCG` by a different version
  (Microsoft, "C++ binary compatibility 2015-2026").
- **libc++**: its types live in the inline namespace `std::__1`; mixing it with libstdc++ in one
  interface is not possible (section 4).

What breaks the ABI of your own library without changing a line that callers wrote:

| Change | Effect on already compiled callers |
|---|---|
| add, remove or reorder a non-static data member; change a member's type | wrong size and wrong offsets, silently |
| add a virtual function that is not the last one, or the first virtual function, or a new base class | wrong vtable slots or layout, silently |
| change a parameter type | new symbol: link error (the safe failure) |
| change only the return type | link error on Windows; silent on Itanium targets |
| make a type non-trivial for the purposes of calls, or the reverse (add a destructor, a copy constructor) | the two sides disagree on register or memory passing, silently |
| change the body of an inline function or a template | both versions exist in the program; which one runs is not defined (a one-definition-rule violation) |
| change a default argument or the value of an enumerator | old callers keep the old value |
| change `alignas`, packing or a compile flag that affects layout (`-fpack-struct`, `-mabi`, `_GLIBCXX_USE_CXX11_ABI`, an `NDEBUG`-dependent member) | silent layout mismatch |

Techniques, with their cost on a hot path:

- **A C interface at the boundary** (`extern "C"`, opaque handles, plain structs with a size
  field): the most stable, and every call is an indirect or PLT call that cannot be inlined.
- **PIMPL**: the public class holds one pointer; the layout behind it is free to change. Costs an
  allocation per object and an indirection per access: keep it off the per-message path.
- **Inline namespaces for versions** (`namespace lib { inline namespace v2 { ... } }`): a layout
  change becomes a symbol change, so a mismatch is a link error, as libstdc++ and libc++ do.
- **Header-only, hot-path code compiled with the caller**: no ABI at all, at the price of
  rebuilding everything together. For latency-critical inner loops this is usually the right
  answer: the stable ABI goes at the coarse boundary, the hot code is templates and inline
  functions inside one build.
- **Check it mechanically.** `abidiff` from libabigail compares the ABIs of two builds of a shared
  library, using their debug information; GCC's `-Wabi-tag` warns when a type with an ABI tag is
  used in a context without it. Neither was run here.

## 7. Review checklist

- For each non-inlined hot call: do the arguments fit the register rules of the target ABI
  (16 bytes and trivial, outside Windows; 8 bytes on Windows)?
- Is a small wrapper type still trivially copyable and trivially destructible? Is there a
  `static_assert`?
- Are views (`span`, `string_view`) passed by value and owners by reference or by move, on purpose?
- Does a public header of a shared library expose standard-library types, and if so are both sides
  built with the same standard library, the same `_GLIBCXX_USE_CXX11_ABI` and the same language
  mode options that affect layout?
- Does a change to a public class alter size, member order, virtual functions or triviality?
- Is the assembly of the call site the evidence, or an assumption?

## Sources

- *System V Application Binary Interface, AMD64 Architecture Processor Supplement*, draft 0.99
  (https://refspecs.linuxbase.org/elf/x86_64-abi-0.99.pdf): sections 3.2.1 to 3.2.3, figure 3.4. The
  current draft is maintained at https://gitlab.com/x86-psABI/x86-64-ABI (not fetched: HTTP 403).
- Microsoft, "x64 calling convention", "x64 software conventions", "x64 stack usage", "Overview of
  ARM64 ABI conventions", "Decorated names", "C++ binary compatibility 2015-2026" (learn.microsoft.com).
- Arm, *Procedure Call Standard for the Arm 64-bit Architecture (AAPCS64)*
  (https://github.com/ARM-software/abi-aa, `aapcs64/aapcs64.rst`).
- Apple, "Writing ARM64 code for Apple platforms" (developer.apple.com/documentation/xcode).
- RISC-V International, *RISC-V ELF psABI*, calling convention chapter
  (https://github.com/riscv-non-isa/riscv-elf-psabi-doc, `riscv-cc.adoc`).
- *Itanium C++ ABI* (https://itanium-cxx-abi.github.io/cxx-abi/abi.html): "non-trivial for the
  purposes of calls", parameter and return rules, mangling.
- GCC manual: "Dual ABI" (libstdc++ manual), "ABI Policy and Guidelines", x86 option
  `-mno-red-zone`; GCC 16 release notes (`std::variant` layout).
- Agner Fog, *Calling conventions for different C++ compilers and operating systems*
  (https://www.agner.org/optimize/calling_conventions.pdf), as a cross-check.
