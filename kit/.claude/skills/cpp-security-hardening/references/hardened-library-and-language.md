# Hardened standard libraries and the language's own safety features

Checked on 2026-11-27 (examples re-run and claims re-checked on 2026-11-30)
against the libc++ 23 and libstdc++ manuals, the microsoft/STL wiki, the
Clang 23.1 and GCC 16.2 documentation, cppreference and the WG21 paper lists, and measured with
GCC 16.2, Clang 23.1 and MSVC 19.51 on Compiler Explorer. The assertion macros themselves and how
they combine with the sanitizers are introduced in
`.claude/skills/cpp-debugging/references/sanitizers-ub-threads-realtime.md`; the flags are listed in
`.claude/skills/cpp-build-tooling/references/warnings-hardening-sanitizers.md`. This file covers
what the checks stop, what they miss, what they cost, and where the language is heading.

## 1. Library hardening: three implementations

A hardened standard library checks a chosen set of preconditions at run time (an index is in
range, a container is not empty, an `optional` holds a value) and stops the program when one is
violated. The checks are a production feature, not a debug mode.

| | libstdc++ (GCC 16) | libc++ 23 | MSVC STL (19.51) |
|---|---|---|---|
| Switch | `-D_GLIBCXX_ASSERTIONS` | `-D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_FAST` (or `_EXTENSIVE`, `_DEBUG`, `_NONE`) | `/D_MSVC_STL_HARDENING=1` |
| Default | defined at `-O0`, undefined with optimisation (libstdc++ manual; GCC 15 and later, earlier releases leave it undefined) | the vendor's choice (`LIBCXX_HARDENING_MODE` when libc++ is built); upstream default is none | off in this release (measured); the STL wiki states the intent to enable it by default later |
| On failure | prints the assertion, then aborts | fast and extensive: a trap instruction, no message; debug: message, then termination | fast-fail: exit `0xC0000409` (measured) |
| ABI | unchanged | unchanged; iterator and `unique_ptr<T[]>` checks need ABI options chosen when libc++ itself is built | unchanged (`_ITERATOR_DEBUG_LEVEL` is the separate, ABI-changing mechanism) |
| Heavier mode for tests | `_GLIBCXX_DEBUG` (changes container layout: whole program or nothing) | `_LIBCPP_HARDENING_MODE_DEBUG` | Debug runtime with `_ITERATOR_DEBUG_LEVEL=2` |

The macro must have the same value in every translation unit that includes a library header, and
it must be defined before the first header: put it on the command line of the whole build, not in
a source file.

## 2. What is checked: a measured matrix

<!-- test: gcc | -O2 -D_GLIBCXX_ASSERTIONS | args vector-index | exit 134 -->
<!-- test: gcc | -O2 -D_GLIBCXX_ASSERTIONS | args optional-deref | exit 134 -->
<!-- test: gcc | -O2 -D_GLIBCXX_ASSERTIONS | args unique-ptr-deref | exit 134 -->
<!-- test: gcc | -O2 -D_GLIBCXX_ASSERTIONS | args iterator-past-end | exit 3 -->
<!-- test: gcc | -O2 -D_GLIBCXX_DEBUG | args iterator-past-end | exit 134 -->
<!-- test: gcc | -O2 -D_GLIBCXX_ASSERTIONS | args data-pointer | exit 3 -->
<!-- test: gcc | -O2 | args span-index | exit 3 -->
<!-- test: libcxx | -O2 -D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_FAST | args span-index | exit 132 -->
<!-- test: libcxx | -O2 -D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_FAST | args string-view-remove-prefix | exit 132 -->
<!-- test: libcxx | -O2 -D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_FAST | args vector-pop-empty | exit 132 -->
<!-- test: libcxx | -O2 -D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_FAST | args iterator-past-end | exit 3 -->
<!-- test: libcxx | -O2 -D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_DEBUG | args vector-index | exit 134 -->
<!-- test: libcxx | -O2 -D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_EXTENSIVE | args span-first | exit 132 -->
<!-- test: libcxx | -O2 -D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_DEBUG | args unique-ptr-deref | exit 0 -->
<!-- test: msvc | /O2 /D_MSVC_STL_HARDENING=1 | args unique-ptr-deref | exit 3221225477 -->
<!-- test: msvc | /O2 | args vector-index | exit 3 -->
<!-- test: msvc | /O2 /D_MSVC_STL_HARDENING=1 | args vector-index | exit 3221226505 -->
<!-- test: msvc | /O2 /D_MSVC_STL_HARDENING=1 | args optional-deref | exit 3221226505 -->
<!-- test: msvc | /O2 /D_MSVC_STL_HARDENING=1 | args iterator-past-end | exit 3 -->
```cpp
// C++20
// Which precondition violations does a hardened standard library stop?
// Run with one operation name; the process is expected to be terminated by the library.
#include <array>
#include <cstdio>
#include <memory>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <vector>

int main(int argc, char** argv) {
    const std::string_view operation = argc > 1 ? argv[1] : "";
    const std::size_t four = static_cast<std::size_t>(argc) + 2;      // 4 when run with one argument

    std::vector<int> numbers{1, 2, 3, 4};
    std::vector<int> nothing;
    std::array<int, 4> fixed{1, 2, 3, 4};
    std::string text = "abcd";
    const std::string_view view = text;
    const std::span<int> window{numbers};
    std::optional<int> missing;
    std::unique_ptr<int> null_pointer;
    long result = 0;

    if (operation == "vector-index") { result = numbers[four]; }
    else if (operation == "vector-front-empty") { result = nothing.front(); }
    else if (operation == "vector-pop-empty") { nothing.pop_back(); }
    else if (operation == "array-index") { result = fixed[four]; }
    else if (operation == "string-index") { result = text[four + 1]; }      // [size()] is valid: the terminator
    else if (operation == "string-view-index") { result = view[four]; }
    else if (operation == "string-view-remove-prefix") { std::string_view copy = view; copy.remove_prefix(four + 1); result = static_cast<long>(copy.size()); }
    else if (operation == "span-index") { result = window[four]; }
    else if (operation == "span-first") { result = static_cast<long>(window.first(four + 1).size()); }
    else if (operation == "optional-deref") { result = *missing; }
    else if (operation == "unique-ptr-deref") { result = *null_pointer; }
    else if (operation == "iterator-past-end") { result = *(numbers.begin() + static_cast<std::ptrdiff_t>(four)); }
    else if (operation == "data-pointer") { result = numbers.data()[four]; }
    else { std::puts("no operation selected"); return 0; }

    std::printf("not stopped: %s returned %ld\n", argv[1], result);
    return 3;
}
```

"stopped" means the library terminated the process before the access; "not stopped" means the
program printed its message and returned 3, or crashed later on its own.

| Operation | libstdc++ `_GLIBCXX_ASSERTIONS` | libc++ fast and extensive | MSVC `_MSVC_STL_HARDENING=1` |
|---|---|---|---|
| `vector::operator[]` out of range | stopped | stopped | stopped |
| `vector::front()` on empty | stopped | stopped | stopped |
| `vector::pop_back()` on empty | stopped | stopped | stopped |
| `array::operator[]` out of range | stopped | stopped | stopped |
| `string::operator[]` beyond `size()` | stopped | stopped | stopped |
| `string_view::operator[]` out of range | stopped | stopped | stopped |
| `string_view::remove_prefix` too large | stopped | stopped | stopped |
| `span::operator[]` out of range | stopped | stopped | stopped |
| `span::first(n)` with `n > size()` | stopped | stopped | stopped |
| `*optional` when empty | stopped | stopped | stopped |
| `*unique_ptr` when null | stopped | **not stopped** (also not in extensive or debug mode) | not stopped by the library (access violation) |
| `*(v.begin() + n)` past the end | **not stopped** (stopped with `_GLIBCXX_DEBUG`) | **not stopped** | **not stopped** |
| `v.data()[n]` past the end | not stopped | not stopped | not stopped |

Without any switch none of the rows is stopped by the library on any of the three.

What the matrix means for code:

- **Index through the container or the view, not through `data()` or a raw pointer.** The check
  lives in `operator[]`, `front`, `back`, `first`, `subspan`. A pointer obtained from `data()` has
  left the checked world; so has an iterator, unless the library was built with bounded iterators.
- **Iterators are unchecked in the production modes.** libc++ documents that iterator checks need
  `_LIBCPP_ABI_BOUNDED_ITERATORS` and related ABI options set when libc++ itself is built; a
  distribution's libc++ normally does not have them. A range-based `for` is therefore free of
  checks, which is what a hot loop wants, and safe only because it cannot run past `end()` by
  construction. Manual iterator arithmetic gets neither property.
- **Null smart-pointer dereference is not uniformly covered.** libc++ puts null checks in its
  `non-null` category, which the fast mode leaves out because a null dereference does not
  compromise memory safety on platforms where page zero is unmapped (the extensive and debug
  modes include the category). In the measurement no libc++ mode stopped `*unique_ptr`, and the
  optimised program took a path that made no sense (exit 0), which is what undefined behaviour
  permits. The libc++ 23 source explains it: `unique_ptr::operator*` contains no assertion; the
  only check in `<__memory/unique_ptr.h>` is the bounds check of `unique_ptr<T[]>::operator[]`,
  which needs the bounded `unique_ptr` ABI option.
- **Lifetime is not covered at all.** No library mode detects a dangling `string_view`.

## 3. Cost, and how to keep it off the hot path

What the sources say, all without a guarantee for your code:

- libc++ describes the fast mode as security-critical checks "that can be done with relatively
  little overhead in constant time" and intended for production; it recommends benchmarking the
  extensive mode before adopting it, and gives no performance commitment for the debug mode.
- P3471R4 reports a deployment across hundreds of millions of lines at one company with a
  measured cost "as low as 0.3%" and more than a thousand bugs found. That is one organisation's
  aggregate over services, not a statement about a tight loop.
- The OpenSSF compiler hardening guide notes that `_GLIBCXX_ASSERTIONS` "can have a non-trivial
  impact on performance" in some libstdc++ versions and cites reports of slowdowns of up to 6%.

Mechanically a check is a compare and a branch to a cold block. The cost that matters is not the
branch but what the check prevents: a loop with a checked `v[i]` whose bound the compiler cannot
relate to `v.size()` keeps a compare per iteration and may fail to vectorise.

Method for a hot path:

1. Build the release configuration twice, with and without the macro; nothing else may differ.
2. Compare the latency distribution of the path (p50, p99, p99.9, max), not the mean, with the
   harness of `.claude/skills/cpp-profiling-observability/SKILL.md`.
3. If a difference shows, find the loop with `perf annotate` and look for the compare and the
   call or trap (`__glibcxx_assert_fail`, `ud2` or `brk`) inside it.
4. Remove the check by making it provable, not by turning hardening off:
   - iterate with a range-based `for`, an algorithm, or over a `std::span` taken once outside
     the loop;
   - hoist one explicit check (`if (n > v.size()) return error;`) so the compiler can derive the
     rest;
   - take `first(n)` or `subspan` once (one check), then iterate the result.
5. Only if that fails, exempt the one function and write down why. libstdc++ has no per-function
   switch; a narrow, reviewed use of `data()` with a comment is the honest form.

## 4. C++26: hardening in the standard

- **P3471R4 "Standard library hardening" is part of the C++26 working draft.** It defines a
  *hardened implementation* and *hardened preconditions*: in a hardened implementation, violating
  one is a contract violation (the C++26 contracts model, P2900R14), and the check cannot be
  switched off with the *ignore* semantic. The paper covers element access and similar operations
  of the sequence containers, `span`, `mdspan`, the string classes, `optional`, `expected` and a
  few more. P3697R1 and P3878R1 are follow-ups in the same row of the support table.
- **How to request a hardened implementation is implementation-defined**; the paper expects a
  compiler flag or a macro such as the ones in section 1.
- **Status** (cppreference "Compiler support for C++26", read 2026-11-27): libstdc++ 15 partial,
  MSVC STL 19.44 and 19.50 partial, no entry for libc++, although libc++'s hardening modes are the
  implementation the paper is based on. Treat the table as the conformance claim and section 2 as
  what the libraries do today.
- **libc++ 23 exposes the contract semantics experimentally**:
  `-D_LIBCPP_ASSERTION_SEMANTIC=_LIBCPP_ASSERTION_SEMANTIC_OBSERVE` (log and continue, for a
  roll-out period only: continuing after a failed hardening check is undefined behaviour),
  `_QUICK_ENFORCE` (trap; the default of the fast and extensive modes) and `_ENFORCE` (message,
  then terminate; the default of the debug mode). Its documentation marks the feature
  experimental and unavailable in C++03 mode.
- C++26 is a draft (`.claude/rules/cpp/cpp-standard.md`): use the vendor switches today.

## 5. Uninitialised variables: `-ftrivial-auto-var-init`, erroneous behaviour, `[[indeterminate]]`

The rules:

- **Up to C++23** an automatic variable without an initialiser has an indeterminate value and
  reading it is undefined behaviour.
- **C++26 (P2795R5)**: it has an *erroneous value*, fixed by the implementation; reading it is
  *erroneous behaviour*: well defined, wrong, and the implementation is allowed and encouraged to
  diagnose it and may terminate. `[[indeterminate]]` on the declaration restores the old state for
  that variable. The optimiser may no longer treat the read as impossible in general, but the
  value is not promised to be zero.
- **GCC 16 implements it.** In `-std=c++26` mode automatic variables without an initialiser are
  zero-initialised unless `-ftrivial-auto-var-init=` says otherwise (GCC manual), padding
  excluded. Clang 23.1 does not implement the paper.
- **The flag, in every standard mode** (GCC 12 and later, Clang): `-ftrivial-auto-var-init=zero`
  or `=pattern`. `pattern` is for finding bugs: GCC fills with the byte `0xFE` and says the value
  may change. Both compilers still treat the variable as uninitialised for warnings. A variable is
  exempted with the attribute `uninitialized`: `[[gnu::uninitialized]]` on GCC,
  `[[clang::uninitialized]]` on Clang; each compiler ignores the other's spelling with a warning
  (measured), so hide it behind a macro.
  Clang also has `-ftrivial-auto-var-init-max-size=<bytes>` to skip large variables. How the two
  compilers differ in what the optimiser then does is measured in
  `memory-safety-bug-classes.md` section 4.

The hot-path cost is real and specific: large local buffers. Measured with a 4096-byte
`std::array<char, 4096>` passed to a function the compiler cannot see into:

| Build | Code before the call |
|---|---|
| GCC 16.2 `-std=c++23 -O2` | none |
| GCC 16.2 `-std=c++23 -O2 -ftrivial-auto-var-init=zero` | `call memset` (4096 bytes) |
| GCC 16.2 `-std=c++26 -O2` | `call memset` (4096 bytes) |
| GCC 16.2 `-std=c++26 -O2`, variable marked `[[indeterminate]]` | none |
| Clang 23.1 `-std=c++26 -O2` | none (paper not implemented) |
| Clang 23.1 `-std=c++23 -O2 -ftrivial-auto-var-init=zero` | `call memset` |

With a callee the compiler knows (`snprintf` into the buffer, and no read of the buffer
afterwards, in the same experiment), Clang removed the `memset` as a dead store and GCC 16.2 kept
it. So: **moving a GCC code base to C++26 adds a clear of every uninitialised local buffer that
the optimiser cannot prove dead, and in this measurement it proved none.** Find them
before the switch (`-Wuninitialized` does not list them; search for large local arrays on the hot
path and compare the assembly), and opt out only where the buffer is provably written before it
is read:

```cpp
// C++26
// A large scratch buffer on a hot path: opt out of the C++26 automatic initialisation, on purpose.
#include <array>
#include <cstddef>
#include <cstdio>

#if __has_cpp_attribute(indeterminate)
#  define SCRATCH_UNINITIALISED [[indeterminate]]
#else
#  define SCRATCH_UNINITIALISED
#endif

int format_price(char* out, std::size_t capacity, long ticks) {
    return std::snprintf(out, capacity, "%ld.%02ld", ticks / 100, ticks % 100);
}

int main(int argc, char**) {
    std::array<char, 4096> scratch SCRATCH_UNINITIALISED;     // written by format_price before any read
    const int written = format_price(scratch.data(), scratch.size(), 123400L + argc);
    if (written < 0 || static_cast<std::size_t>(written) >= scratch.size()) { return 1; }
    std::puts(scratch.data());
    return 0;
}
```

`__has_cpp_attribute(indeterminate)` keeps the file valid for compilers and standards without the
attribute. An opt-out is a promise that no read precedes the first write; it puts back the
undefined behaviour for that variable, so it belongs on scratch buffers, not on fields of a
message that is sent out.

## 6. Lifetime: what the compilers diagnose

There is no `-Wlifetime` option in Clang 23.1 or GCC 16.2: neither diagnostics reference lists
one. What exists:

| Compiler | Diagnostic | Finds |
|---|---|---|
| Clang | `-Wdangling` and its group (`-Wdangling-gsl`, `-Wdangling-field`, `-Wdangling-assignment`, `-Wdangling-capture`), on by default | a reference, pointer or view initialised from a temporary that dies at the end of the full expression, including through functions annotated `[[clang::lifetimebound]]` and for types marked `[[gsl::Owner]]` and `[[gsl::Pointer]]` |
| Clang 23 | `-Wlifetime-safety` (new in this release; a flow-sensitive analysis inside one function; in `-Weverything`, not in `-Wall`) with `-Wlifetime-safety-suggestions` to propose missing annotations | use after scope and use after free within a function |
| Clang | `[[clang::lifetime_capture_by(x)]]` | a parameter that is stored in `x` and must outlive it |
| GCC | `-Wdangling-reference` (C++), `-Wdangling-pointer=n` | a reference bound to a temporary through a function call, by heuristic; uses of pointers to locals after their scope |

<!-- test: clang | -O1 -g -DSHOW_DEFECTS -fsanitize=address,undefined | expect /stack-use-after-scope/ | exit nonzero -->
```cpp
// C++20
// Lifetime annotations turn a dangling reference into a compile-time warning (Clang).
#include <string>
#include <string_view>
#include <utility>

#if defined(__clang__) && !defined(NO_LIFETIME_ANNOTATIONS)
#  define LIFETIME_BOUND [[clang::lifetimebound]]
#else
#  define LIFETIME_BOUND
#endif

class Endpoint {
public:
    explicit Endpoint(std::string host) : host_(std::move(host)) {}
    // The result refers into *this: it must not outlive the object it was called on.
    const std::string& host() const LIFETIME_BOUND { return host_; }

private:
    std::string host_;
};

// The result refers into `text`: it must not outlive the argument.
std::string_view first_word(const std::string& text LIFETIME_BOUND) {
    const std::string_view view = text;
    return view.substr(0, view.find(' '));
}

Endpoint load() { return Endpoint{"gateway-01 primary"}; }

int main() {
    const Endpoint endpoint = load();
    const std::string& host = endpoint.host();              // endpoint outlives host
    const std::string_view word = first_word(host);         // host outlives word
#ifdef SHOW_DEFECTS
    const std::string& gone = load().host();                // the temporary dies at the semicolon
    const std::string_view lost = first_word(std::string{"alpha beta"});
    return static_cast<int>(gone.size() + lost.size() + word.size());
#else
    return word == "gateway-01" ? 0 : 1;
#endif
}
```

Measured with `-DSHOW_DEFECTS`:

| Build | Result |
|---|---|
| Clang 23.1 `-Wall -Wextra` | two warnings: "temporary bound to local reference 'gone' will be destroyed at the end of the full-expression" and "temporary whose address is used as value of local variable 'lost' will be destroyed at the end of the full-expression", both `[-Wdangling]` |
| Clang 23.1, annotations removed (`-DNO_LIFETIME_ANNOTATIONS`), with or without `-Wlifetime-safety` | **no warning** |
| Clang 23.1 with annotations and `-Wlifetime-safety` | the two above plus "temporary object does not live long enough" `[-Wlifetime-safety-use-after-scope]` |
| GCC 16.2 `-Wall -Wextra` | one warning, for `gone` only: "possibly dangling reference to a temporary" `[-Wdangling-reference]` |
| Clang 23.1 ASan with UBSan, `-O1` | `stack-use-after-scope` at run time, on this path only |

The annotation is what carries the fact "the result points into this argument" across the call.
Without it the compiler sees a function that returns a reference and knows nothing more. So:

- **Annotate accessors and view-returning functions in your own vocabulary types**: `const T&
  get() const [[clang::lifetimebound]]`, `string_view name() const [[clang::lifetimebound]]`,
  constructors of view types. Hide the spelling behind a macro, as the example does, because GCC
  and MSVC do not know the attribute.
- **Mark your own view and owner types** `[[gsl::Pointer]]` and `[[gsl::Owner]]` so that the
  `-Wdangling-gsl` logic applies to them: a Pointer built from an Owner is treated as pointing
  inside it, and as dangling when the Owner's lifetime ends (Clang attribute reference).
- **Treat a `-Wdangling` warning as an error in new code.** It has no run-time cost and the
  defects it finds are ones ASan sees only when a test runs that line.
- **Build with Clang in CI even when the product ships with GCC or MSVC**, for these diagnostics
  alone.

## 7. Bounds at compile time: `-Wunsafe-buffer-usage` and `-fbounds-safety`

**`-Wunsafe-buffer-usage` (Clang, opt-in, C++).** It reports every place where a raw pointer is
used as a buffer: indexing with `[]`, pointer arithmetic, bounds-unsafe C functions such as
`memcpy` (sub-warning `-Wunsafe-buffer-usage-in-libc-call`), and operations on
`unique_ptr<T[]>`. It is one half of a programming model; the other half is a hardened library
(section 1): once every buffer access goes through `std::span`, `std::array`, `std::vector` or
`std::string_view`, and those are checked, spatial safety follows from the convention.

Measured on Clang 23.1: a loop `total += values[i]` over `const int* values` gives "unsafe buffer
access [-Wunsafe-buffer-usage]"; the same loop over `std::span<const int>` gives nothing.

Adoption, as Clang's "C++ Safe Buffers" document lays it out:

- turn it on per directory or target, new code first; it is far too noisy for a whole legacy tree;
- `-fsafe-buffer-usage-suggestions` (marked experimental) adds fix-it hints that rewrite pointer
  parameters to `span`;
- `#pragma clang unsafe_buffer_usage begin` / `end` marks a reviewed region and silences it;
- `[[clang::unsafe_buffer_usage]]` on a function says "callers of this need review" and produces
  a warning at each call;
- constructing `std::span(ptr, size)` is where bounds information is created from nothing: the
  size must be the real size of the buffer. The document's rule is to receive a `span` from the
  caller instead of building one.

**`-fbounds-safety` (C).** A language extension that attaches bounds to pointers
(`__counted_by(n)`, `__sized_by(n)`, `__ended_by(p)`, `__single`) and turns out-of-bounds accesses
into traps. Clang 23.1 ships the design document with the note that the feature "is not available
for users yet"; the command-line reference has no `-fbounds-safety` option. It is for C, not C++.
The related attribute `counted_by` ties a structure's flexible array member to the field that
holds its length; GCC 16's release notes extend it to members of pointer type.

## 8. The Guidelines Support Library

Microsoft's GSL (v5.0.1, September 2026; header-only, MIT) carries the types the C++ Core
Guidelines refer to. The ones that matter for safety:

| Type | What it does | Cost |
|---|---|---|
| `gsl::span<T>` | like `std::span`, with bounds checking that is always on; a failed check calls `std::terminate` | a compare per access, in every build |
| `gsl::not_null<P>` | a pointer or smart pointer that cannot be null; checked once in the constructor | none on dereference; no size overhead |
| `gsl::strict_not_null<P>` | the same with explicit constructors | the same |
| `gsl::narrow<T>(x)` | a narrowing conversion that throws `gsl::narrowing_error` when the value changes | a compare; needs exceptions |
| `gsl::narrow_cast<T>(x)` | a marked, unchecked narrowing conversion: a searchable `static_cast` | none |
| `Expects(c)`, `Ensures(c)` | pre- and postcondition checks that terminate on failure | a compare, in every build |

Guidance: with a hardened standard library, `std::span` gives the same guarantee as `gsl::span`
and is the vocabulary type other libraries accept; `gsl::span` is the choice where the library
cannot be hardened. `gsl::not_null` has no standard equivalent and documents an interface
precisely: take `not_null<T*>` and the callee needs no null check. Without exceptions use
`std::in_range` (C++20) instead of `gsl::narrow` (`input-handling.md` section 2).

## 9. Profiles and "Safe C++": status

Only what the WG21 paper lists show, as of the October 2026 mailing:

- **Profiles are proposals, not part of C++26.** Neither cppreference's C++26 page nor its
  compiler-support table mentions them. The papers in circulation include the framework
  (P3589R3, "C++ Profiles: The Framework", revised July 2026), "Core safety profiles for C++26"
  (P3081R2, 2025), an initialisation profile (P4222R3) with proposed wording (P4416R0), an
  invalidation profile (P4418R0, wording P4417R0), a type-safety profile (P3984R0), critical
  papers (P3586R0, "The Plethora of Problems With Profiles"), and an implementation-status report
  (P4415R0). The discussion is active in SG23 and EWG; nothing here can be relied on in a build.
- **P3390R0 "Safe C++"** (September 2024) proposed a borrow-checked superset. The 2025 and 2026
  paper lists contain no revision of it.
- **What did land in the C++26 draft**: erroneous behaviour for uninitialised reads (P2795R5),
  standard library hardening (P3471R4) and contracts (P2900R14). These are the pieces to plan
  around.

Practical consequence: the enforceable subset today is a hardened library, the compile-time
diagnostics of sections 6 and 7, clang-tidy's `cppcoreguidelines-pro-bounds-*` and
`cppcoreguidelines-pro-type-*` checks, and the review checklist. A plan that waits for a
standard profile has no date.

## Sources

- libc++ 23, "Hardening Modes": https://releases.llvm.org/23.1.0/projects/libcxx/docs/Hardening.html
- libstdc++ manual, "Macros": https://gcc.gnu.org/onlinedocs/libstdc++/manual/using_macros.html
- microsoft/STL wiki, "STL Hardening" and "Changelog" (MSVC Build Tools 14.50).
- P3471R4, "Standard library hardening"; P2795R5; P2900R14; cppreference, "Compiler support for
  C++26" and "Undefined behavior" (erroneous behaviour).
- GCC 16.2 manual: `-ftrivial-auto-var-init`, the `uninitialized` attribute, `-Wdangling-pointer`;
  GCC 16 release notes (P2795R5, `counted_by` for pointers).
- Clang 23.1: "C++ Safe Buffers", "-fbounds-safety: Enforcing bounds safety for C", attribute
  reference (`lifetimebound`, `lifetime_capture_by`, `gsl::Owner`, `gsl::Pointer`,
  `uninitialized`), diagnostics reference, release notes (`-Wlifetime-safety`).
- OpenSSF, "Compiler Options Hardening Guide for C and C++".
- microsoft/GSL: README and `docs/headers.md`, release v5.0.1.
- WG21 paper lists for 2025 and 2026: https://www.open-std.org/jtc1/sc22/wg21/docs/papers/
