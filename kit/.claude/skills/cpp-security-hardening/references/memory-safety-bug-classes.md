# Memory-safety bug classes in C++: one defect of each, and what catches it

Checked on 2026-11-27 (examples re-run and claims re-checked on 2026-11-30)
with GCC 16.2 (libstdc++ 16), Clang 23.1 (libstdc++ 15 and libc++ 23) and
MSVC 19.51 on Compiler Explorer. Every result in the tables below was produced by the programs
shown, with the flags shown. How the sanitizers work, their options and their blind spots are in
`.claude/skills/cpp-debugging/references/sanitizers-memory.md` and
`.claude/skills/cpp-debugging/references/sanitizers-ub-threads-realtime.md`; this file is about the
classes and about which layer stops which class.

## 1. The classes

| Class | The defect | Where C++ code gets it | Found in test by | Limited in production by |
|---|---|---|---|---|
| Spatial | an access outside the object: overflow, underflow, over-read | pointer and length passed separately, `operator[]`, `memcpy`, C strings, an index from input | ASan; library hardening; `-Wunsafe-buffer-usage` (Clang) at compile time | library hardening, `_FORTIFY_SOURCE`, stack protector, MTE or GWP-ASan |
| Temporal | an access after the object's lifetime ended: use after free, after scope, after reallocation, double free | references and iterators into a container that grows, views of temporaries, lambdas that capture by reference and run later, raw owning pointers | ASan; `-Wdangling` and lifetime annotations (Clang) at compile time | hardened allocators (delayed reuse), MTE; nothing in the compiler flags of section 2 of `compiler-linker-hardening.md` |
| Type confusion | an object used as a type it is not | `static_cast` down a hierarchy, `reinterpret_cast`, a `void*` round trip, a union read through the wrong member | UBSan `vptr` (polymorphic types only; part of GCC's `-fsanitize=undefined`, not of Clang 23.1's), TypeSanitizer (Clang, experimental) | Clang CFI (`cfi-derived-cast`, `cfi-vcall`), Control Flow Guard, PAC |
| Uninitialised | a read of memory that was never written | locals without an initialiser, members a constructor forgot, `malloc`, padding bytes sent out | MSan, Valgrind Memcheck, `-Wuninitialized`, `-Wmaybe-uninitialized` | `-ftrivial-auto-var-init`, the C++26 rule (section 4) |
| Integer | a size, index or offset computed wrongly, which then causes one of the above | multiplication for an allocation size, signed and unsigned mixed, narrowing, a length that underflows | UBSan (`signed-integer-overflow`; Clang: `unsigned-integer-overflow`, `implicit-conversion`), `-Wconversion` | checked arithmetic in the code; nothing in a flag |

Two things follow from the last two columns.

- **A test-time tool finds the defect only on the path a test executes.** A production mitigation
  acts on every path but only turns a subset of the defects into a clean stop.
- **Integer defects have no production mitigation.** The wrapped multiplication is well defined
  for unsigned types; nothing is wrong until the small buffer is used. The check has to be in the
  code (`input-handling.md` section 2).

## 2. One program, six defects

The program runs nothing unsafe without an argument, so it builds and runs clean in every
configuration. Each argument selects one defect.

<!-- test: gcc | -g -O1 -fsanitize=address | args spatial-raw 0123456789abcdefghijklmnopqrstuvwxyz0123456789 | expect /stack-buffer-overflow/ | exit nonzero -->
<!-- test: clang | -g -O1 -fsanitize=address | args spatial-raw 0123456789abcdefghijklmnopqrstuvwxyz0123456789 | expect /stack-buffer-overflow/ | exit nonzero -->
<!-- test: gcc | -O2 | args spatial-raw 0123456789abcdefghijklmnopqrstuvwxyz0123456789 | expect /01234567/ | exit 0 -->
<!-- test: gcc | -O2 -D_FORTIFY_SOURCE=3 | args spatial-raw 0123456789abcdefghijklmnopqrstuvwxyz0123456789 | expect /buffer overflow detected/ | exit 134 -->
<!-- test: clang | -O2 -D_FORTIFY_SOURCE=2 | args spatial-raw 0123456789abcdefghijklmnopqrstuvwxyz0123456789 | expect /buffer overflow detected/ | exit 134 -->
<!-- test: gcc | -O2 -fstack-protector-strong | args spatial-raw 0123456789abcdefghijklmnopqrstuvwxyz0123456789 | expect /stack smashing detected/ | exit 134 -->
<!-- test: clang | -O2 -fstack-protector-strong | args spatial-raw 0123456789abcdefghijklmnopqrstuvwxyz0123456789 | expect /stack smashing detected/ | exit 134 -->
<!-- test: msvc | /O2 | args spatial-raw 0123456789abcdefghijklmnopqrstuvwxyz0123456789 | exit 3221226505 -->
<!-- test: msvc | /O2 /GS- | args spatial-raw 0123456789abcdefghijklmnopqrstuvwxyz0123456789 | exit 0 -->
<!-- test: gcc | -O2 | args spatial-library | exit 0 -->
<!-- test: gcc | -O2 -D_GLIBCXX_ASSERTIONS | args spatial-library | expect /__n < this->size\(\)/ | exit 134 -->
<!-- test: libcxx | -O2 -D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_FAST | args spatial-library | exit 132 -->
<!-- test: gcc | -g -O1 -fsanitize=address | args spatial-library | expect /heap-buffer-overflow/ | exit nonzero -->
<!-- test: gcc | -g -O1 -fsanitize=address | args temporal | expect /heap-use-after-free/ | exit nonzero -->
<!-- test: clang | -g -O1 -fsanitize=address | args temporal | expect /heap-use-after-free/ | exit nonzero -->
<!-- test: clang | -g -O1 -fsanitize=vptr -fno-sanitize-recover=all | args type | expect /downcast of address .* which does not point to an object of type 'const Polygon'/ | exit nonzero -->
<!-- test: gcc | -g -O1 -fsanitize=undefined -fno-sanitize-recover=all | args type | exit 0 -->
<!-- test: gcc | -g -O1 -fsanitize=address | args type | expect /heap-buffer-overflow/ | exit nonzero -->
<!-- test: clang | -O2 -flto -fvisibility=hidden -fsanitize=cfi | args type | exit 132 -->
<!-- test: clang | -O2 -flto -fvisibility=hidden -fsanitize=cfi -fno-sanitize-trap=cfi | args type | expect /control flow integrity check for type 'Polygon' failed during base-to-derived cast/ | exit nonzero -->
<!-- test: gcc | -g -O1 -fsanitize=vptr -fno-sanitize-recover=all | args type | exit 0 -->
<!-- test: clang | -g -O0 -fsanitize=memory | args uninitialised | expect /use-of-uninitialized-value/ | exit nonzero -->
<!-- test: clang | -g -O1 -fsanitize=memory | args uninitialised | exit 1 -->
<!-- test: clang | -g -O1 -fsanitize=unsigned-integer-overflow -fno-sanitize-recover=all | args integer | expect /unsigned integer overflow: 268435457 \* 16/ | exit nonzero -->
<!-- test: gcc | -g -O1 -fsanitize=address | args integer | expect /heap-buffer-overflow/ | exit nonzero -->
<!-- test: clang | -g -O0 -fsanitize=address | args integer | expect /heap-buffer-overflow/ | exit nonzero -->
<!-- test: clang | -g -O1 -fsanitize=address | args integer | exit 1 -->
```cpp
// C++20
// One planted defect per memory-safety bug class. With no argument nothing unsafe runs.
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <string_view>
#include <vector>

// Spatial, raw memory: the length comes from the caller and is never compared with the buffer.
int spatial_raw(std::string_view text) {
    std::array<char, 8> field{};
    std::memcpy(field.data(), text.data(), text.size());        // defect when text.size() > 8
    std::printf("%.8s\n", field.data());
    return 0;
}

// Spatial, through the library: operator[] has a precondition and no check of its own.
int spatial_library(const std::vector<int>& values, std::size_t index) {
    return values[index];                                       // defect when index >= size()
}

// Temporal: a reference into a vector outlives the reallocation that frees its target.
int temporal() {
    std::vector<int> values{1, 2, 3};
    const int& first = values.front();
    values.resize(values.capacity() + 1);                       // reallocates: `first` dangles
    return first;                                               // defect: read of freed memory
}

struct Shape {
    virtual ~Shape() = default;
    virtual int sides() const = 0;
};
struct Circle final : Shape {
    int sides() const override { return 0; }
};
struct Polygon final : Shape {
    std::array<std::int64_t, 4> corners{10, 20, 30, 40};
    int sides() const override { return 4; }
};

// Type confusion: static_cast trusts the programmer about the dynamic type.
std::int64_t type_confusion(const Shape& shape) {
    const auto& polygon = static_cast<const Polygon&>(shape);   // defect when shape is a Circle
    return polygon.corners[3];
}

void maybe_set(int* out, bool set) {
    if (set) { *out = 1; }
}

// Uninitialised: the value is read on a path that never wrote it.
int uninitialised(bool set) {
    int flag;
    maybe_set(&flag, set);
    if (flag != 0) { return 1; }                                // defect when set is false
    return 0;
}

struct Record {
    std::uint64_t id;
    std::uint64_t value;
};

// Integer: the size computation wraps in 32 bits, the allocation is small, the loop is not.
std::uint64_t integer(std::uint32_t count) {
    const std::uint32_t bytes = count * static_cast<std::uint32_t>(sizeof(Record));   // defect: wraps
    const std::unique_ptr<void, void (*)(void*)> storage{std::malloc(bytes), std::free};
    if (storage == nullptr) { return 0; }
    auto* records = static_cast<Record*>(storage.get());
    const std::uint32_t touched = count < 2 ? count : 2;        // keep the damage small for the demo
    std::uint64_t sum = 0;
    for (std::uint32_t i = 0; i < touched; ++i) {
        records[i] = Record{i, i};
        sum += records[i].value;
    }
    return sum;
}

int main(int argc, char** argv) {
    const std::string_view which = argc > 1 ? argv[1] : "";
    if (which == "spatial-raw") { return spatial_raw(argc > 2 ? argv[2] : "short"); }
    if (which == "spatial-library") { return spatial_library(std::vector<int>(4), 4); }
    if (which == "temporal") { return temporal(); }
    if (which == "type") { return static_cast<int>(type_confusion(*std::make_unique<Circle>())); }
    if (which == "uninitialised") { return uninitialised(false); }
    if (which == "integer") { return static_cast<int>(integer(0x10000001U)); }
    std::puts("usage: spatial-raw | spatial-library | temporal | type | uninitialised | integer");
    return 0;
}
```

Measured (exit status in brackets; 134 is `SIGABRT`, 132 is `SIGILL`, 139 is `SIGSEGV`):

| Argument | No protection, `-O2` | Test-time tool | Production mitigation |
|---|---|---|---|
| `spatial-raw` with a 46-character text | GCC: prints `01234567`, exit 0, the stack is silently corrupted. Clang: `SIGSEGV` | ASan, both compilers: `stack-buffer-overflow` | `-D_FORTIFY_SOURCE=2` or `=3` at `-O2`, both compilers: `*** buffer overflow detected ***` [134]. `-fstack-protector-strong`, both: `*** stack smashing detected ***` [134]. MSVC `/O2` (`/GS` is on by default): exit `0xC0000409`; with `/GS-`: exit 0 |
| `spatial-library` | exit 0 | ASan on GCC: `heap-buffer-overflow` | `-D_GLIBCXX_ASSERTIONS`: `Assertion '__n < this->size()' failed` [134]. libc++ fast mode: trap [132] |
| `temporal` | a wrong value, no crash | ASan, both: `heap-use-after-free` | none of the compiler or library flags |
| `type` | exit 0, reads past the object | Clang `-fsanitize=vptr`: "downcast of address ... which does not point to an object of type 'const Polygon'". GCC 16.2 `-fsanitize=undefined`, and `-fsanitize=vptr` named explicitly: **no report** for this cast to a reference (the same cast written with pointers was reported by GCC's `vptr` check). ASan on GCC: `heap-buffer-overflow`, because the read happens to leave the smaller object | Clang `-fsanitize=cfi -flto -fvisibility=hidden`: trap [132]; with `-fno-sanitize-trap=cfi` the message "control flow integrity check for type 'Polygon' failed during base-to-derived cast" |
| `uninitialised` | 1 or 0 depending on compiler and level | MSan at `-O0`: `use-of-uninitialized-value`. MSan at `-O1` and `-O2`: **no report** (section 4) | see section 4 |
| `integer` | exit 1, heap corrupted | Clang `-fsanitize=unsigned-integer-overflow`: "unsigned integer overflow: 268435457 * 16 cannot be represented in type 'std::uint32_t'". ASan: `heap-buffer-overflow` at the second record on GCC at `-O1` and on Clang at `-O0`; Clang at `-O1` removed the stores and ASan stayed silent | none |

## 3. What the measurements teach

- **The same overflow is caught by three independent layers, each for a different reason.**
  `_FORTIFY_SOURCE` stops it because the compiler knows the size of `field` at the `memcpy` call.
  The stack protector stops it because the copy ran over the guard value before the function
  returned. ASan stops it because the bytes after `field` are poisoned. Change the defect slightly
  and each layer drops out separately: a loop instead of `memcpy` defeats `_FORTIFY_SOURCE`; an
  overflow that stays inside the frame's other locals defeats the stack protector; code that was
  not built with ASan defeats ASan.
- **GCC without any protection completed the run and returned 0.** A defect that does not crash is
  the normal case, not the lucky one.
- **The optimiser runs before every one of these tools.** A first version of `spatial_raw` copied
  a constant string and returned `field[0]`. Clang's ASan build and the stack-protector builds of
  both compilers ran it to completion with exit status 48, the character `'0'`: the compiler had
  reduced the copy to the one byte that was used. The version above passes the text in from
  `argv` and prints the buffer so that the copy must happen. A planted defect has to be one the
  compiler cannot prove irrelevant, and so does a regression test for a real one.
- **Library hardening and ASan see different things.** `values[4]` on a vector of four elements is
  one past the end. ASan reports it because the vector's capacity is also four; with spare capacity
  it reports only when the container is annotated
  (`.claude/skills/cpp-debugging/references/sanitizers-memory.md`). The library check compares
  with `size()` and does not depend on the allocation.
- **`static_cast` down a hierarchy is checked by the `vptr` check and by Clang CFI, unevenly.**
  Clang 23.1's `-fsanitize=undefined` does not include `vptr`: name it. GCC 16.2's `undefined`
  does include it, and its manual describes it as covering "some conversions" between base and
  derived pointers; in this program it reported the pointer form of the cast and stayed silent on
  the reference form shown. All of them need a polymorphic class. A wrong cast between
  non-polymorphic types is invisible to all of them.
- **Nothing in the production column stops the temporal defect.** That class is handled by
  ownership design, by the compile-time lifetime checks of `hardened-library-and-language.md`
  section 6, and at run time by allocator-level techniques that are probabilistic (GWP-ASan) or
  need hardware (Arm MTE); see `.claude/skills/cpp-debugging/references/sanitizers-memory.md`.

## 4. Uninitialised reads: what the optimiser does first

<!-- test: gcc | -O0 | expect /result [01]/ | exit 0 -->
<!-- test: gcc | -O2 | expect /result 1/ | exit 0 -->
<!-- test: clang | -O2 | expect /result 1/ | exit 0 -->
<!-- test: gcc | -O2 -ftrivial-auto-var-init=zero | expect /result 1/ | exit 0 -->
<!-- test: clang | -O2 -ftrivial-auto-var-init=zero | expect /result 0/ | exit 0 -->
<!-- test: clang | -O2 -ftrivial-auto-var-init=pattern | expect /result 1/ | exit 0 -->
<!-- test: clang | -O2 -fsanitize=memory | expect /result 1/ | exit 0 -->
<!-- test: gcc | -std=c++26 -O2 | expect /result 1/ | exit 0 -->
<!-- test: clang | -std=c++26 -O2 | expect /result 1/ | exit 0 -->
```cpp
// C++20
// An uninitialised read that the optimiser resolves before any tool can see it.
#include <cstdio>

void maybe_set(int* out, bool set) {
    if (set) { *out = 1; }
}

int decide(bool set) {
    int flag;                       // defect: no initialiser
    maybe_set(&flag, set);
    if (flag != 0) { return 1; }
    return 0;
}

int main(int argc, char**) {
    std::printf("result %d\n", decide(argc > 5));
    return 0;
}
```

Run without arguments, `set` is false and `flag` is never written. Measured output:

| Build | GCC 16.2 | Clang 23.1 |
|---|---|---|
| `-O2` | `result 1` | `result 1` |
| `-O2 -ftrivial-auto-var-init=zero` | `result 1` | `result 0` |
| `-O2 -ftrivial-auto-var-init=pattern` | `result 1` | `result 1` |
| `-std=c++26 -O2` | `result 1` | `result 1` |
| `-O2 -fsanitize=memory` | not available | `result 1`, no report |

What happened: after inlining, `flag` is "uninitialised or 1". Reading an uninitialised `int` is
undefined behaviour up to C++23, so the optimiser may pick the only defined possibility and the
function returns 1 without reading anything. MemorySanitizer has nothing left to report.

- **Clang with `=zero` gives the variable the value 0**, and the result follows from it.
- **GCC 16.2 with `=zero` still returned 1.** This agrees with GCC's manual, which says of this
  option that the variable is still considered uninitialised and that "the compiler will perform
  optimization as if the variable were uninitialized". On GCC the option guarantees what the
  memory holds (zero bytes instead of whatever the stack held), which is what stops an
  information leak; it does not make the program behave as if the source had said `int flag = 0;`.
- **C++26 changes the rule, not this result.** P2795R5 makes the read erroneous behaviour: the
  variable holds a fixed value chosen by the implementation, and the implementation may diagnose
  the read or stop. The value need not be zero, so "returned 1" is not a violation. GCC 16
  implements the paper (`-std=c++26`); Clang 23.1 does not: it rejects `[[indeterminate]]` as an
  unknown attribute (measured), and cppreference's compiler-support table lists no Clang version
  for P2795R5.

The rule that survives all of this: **initialise where you declare** (ES.20,
`.claude/rules/cpp/coding-style.md`). The flag and the C++26 rule limit the damage of the cases you
missed; neither turns a missing initialiser into a correct program. Section 5 of
`hardened-library-and-language.md` has the hot-path side: what automatic initialisation costs and
how to opt a buffer out.

## 5. Where each class comes from in real C++

**Spatial.** The pointer and the size travel separately and one of them is wrong. Fix the shape,
not the call: pass `std::span` or a container, index through it, and build the span where the
size is known to be true (at the allocation, or at the trust boundary after the length was
checked). Clang's documentation for `-Wunsafe-buffer-usage` makes the same point about
`std::span(ptr, n)`: the second argument must be the buffer's real size, never the size the caller
would like it to have.

**Temporal.** In modern C++ the common forms are not `delete` followed by use:

- a reference, pointer, iterator or `std::string_view` into a container that then grows, shrinks
  or is moved from (the `temporal` defect above);
- a view or reference bound to a temporary (`first_word(std::string{...})`), section 6 of
  `hardened-library-and-language.md`;
- a lambda or coroutine that captured a local by reference and runs after the scope ended: a
  completion handler, a task posted to another thread, a callback registered and never removed;
- two owners that both believe they own (`shared_ptr` built twice from one raw pointer, a raw
  pointer deleted by the callee and the caller);
- an object destroyed while another thread still uses it. The fix is a lifetime decision (who
  owns the object and who joins whom), not a lock.

Setting a pointer to null after `delete` does not address any of these: the other copies of the
pointer are unchanged, and dereferencing a null pointer is itself undefined behaviour that an
optimiser may assume away, not a guaranteed crash.

**Type confusion.** Every one starts at a cast or at a `void*`: `static_cast<Derived&>(base)`
on a guess, a tag field that disagrees with the union member in use, a C callback whose
`void* user_data` is cast to the wrong type, a message type field from the wire used to choose
the struct to overlay. Use `dynamic_cast` or a visitor where the type is not statically known,
`std::variant` instead of a tagged union, and decode wire data field by field
(`input-handling.md` section 1) instead of overlaying a struct.

**Uninitialised.** Besides locals: a constructor that sets some members, an aggregate that is
value-initialised in one place and default-initialised in another, a buffer whose first `n` bytes
were read from a socket and whose whole length is then sent on, and padding bytes inside a struct
copied to a file or a peer. The last two leak memory contents without any tool reporting a crash;
MSan reports them only when the bytes influence a branch or a system call it intercepts.

**Integer.** The four patterns: a product for an allocation size (`count * sizeof(T)`), a sum of
an offset and a length compared with a limit (`offset + length <= size` wraps), a subtraction of
unsigned values (`size - header` when `size < header`), and a narrowing conversion (a 64-bit
length stored in `int` or `std::uint16_t`). All four are in `input-handling.md` section 2 with
checked forms.

## 6. What this means on a hot path

- The test-time tools cost nothing in production: they are separate builds.
- The production column is paid on every execution. What each item costs, and how to measure it on
  the path that matters, is in `compiler-linker-hardening.md` section 9 and
  `hardened-library-and-language.md` section 3.
- A bounds check that the optimiser can prove is removed; one it cannot prove is a compare and a
  never-taken branch. The way to make checks provable is the same as the way to make code safe:
  iterate over a `std::span` or a range instead of indexing with a separately tracked count.

## Sources

- GCC 16.2 manual: "Program Instrumentation Options" (`-fstack-protector*`, `-fsanitize=`),
  "Options That Control Optimization" (`-ftrivial-auto-var-init`);
  https://gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc/
- Clang 23.1: "Control Flow Integrity", "UndefinedBehaviorSanitizer", "C++ Safe Buffers", command
  line reference; https://releases.llvm.org/23.1.0/tools/clang/docs/
- libc++ 23: "Hardening Modes"; libstdc++ manual: "Macros" (`_GLIBCXX_ASSERTIONS`).
- Linux man-pages 6.19: `feature_test_macros(7)` (`_FORTIFY_SOURCE`).
- Microsoft Learn: `/GS (Buffer Security Check)`.
- P2795R5, "Erroneous behaviour for uninitialized reads"; cppreference, "Compiler support for
  C++26" (read 2026-11-27).
- C++ Core Guidelines: ES.20, ES.48, ES.49, C.146, R.3.
