# Freestanding C++, the toolchain's libraries and the run-time hooks

What the C++ standard promises without an operating system, what GCC and Clang actually ship for a
bare-metal target, which symbols the compiler expects someone to provide, and how to provide them.
Checked on 2026-11-30 against cppreference, the C++23 working draft N4950 and the current C++26
draft (eel.is), the GCC 16.2 manual, the Clang command-line reference, the Itanium C++ ABI, Arm's
C++ ABI supplement (CPPABI32, issue 2026Q3), the newlib 4.6.0 sources and README, the picolibc
1.8.12 README and the ETL 20.49.0 README. Compiled on Compiler Explorer with ARM GCC 16.2.0
(`arm-unknown-eabi`, built with newlib, one library variant), with Clang 23.1 for
`thumbv7em-none-eabi` (compile only: Compiler Explorer has no C++ library for that target), and on
x86-64 with GCC 16.2, Clang 23.1 and MSVC 19.51 where the code is portable. The `nm` outputs quoted
are from those runs.

## 1. Freestanding and hosted, as the standard defines them

- A **freestanding** implementation is one where "execution may happen without an operating system";
  which kind an implementation is, is implementation-defined (cppreference; CWG 1938).
- In a freestanding implementation it is implementation-defined whether the program must define
  `main`, start-up and termination are implementation-defined, start-up "contains the execution of
  constructors for non-local objects with static storage duration", and it is implementation-defined
  whether more than one thread can exist ([basic.start.main] in N4950; cppreference).
- Whatever the environment, "the function `main` shall not be used within a program" and it "shall
  not be declared with a linkage-specification" ([basic.start.main]/3, N4950). A C++ reset handler
  therefore calls a function with another name (`firmware_main` in this skill), and GCC 16.2 warns
  under `-Wpedantic` in hosted mode when C++ code calls `main`.
- `__STDC_HOSTED__` is 1 for a hosted implementation and 0 for a freestanding one; GCC sets 0 under
  `-ffreestanding` (GCC manual, "Standards").

**Headers a freestanding implementation must provide.** C++23 (N4950 [compliance], Table 27):
`<cstddef>`, `<cfloat>`, `<climits>`, `<limits>`, `<version>`, `<cstdint>`, `<cstdlib>`, `<new>`,
`<typeinfo>`, `<source_location>`, `<exception>`, `<initializer_list>`, `<compare>`, `<coroutine>`,
`<cstdarg>`, `<concepts>`, `<type_traits>`, `<bit>`, `<atomic>`, `<utility>`, `<tuple>`, `<memory>`,
`<functional>`, `<ratio>`, `<iterator>`, `<ranges>`. Several are partial: only the items marked
"freestanding" in their synopses are required (`<cstdlib>`, `<memory>`, `<functional>`,
`<iterator>`, `<ranges>`).

The current C++26 draft (a draft, not a standard; `.claude/rules/cpp/cpp-standard.md`) adds
`<optional>`, `<variant>`, `<expected>`, `<array>`, `<inplace_vector>`, `<span>`, `<mdspan>`,
`<algorithm>`, `<numeric>`, `<string_view>`, `<contracts>`, `<debugging>`, `<stdbit.h>` and parts of
`<string>`, `<cstring>`, `<cwchar>`, `<charconv>`, `<cmath>`, `<random>`, `<cerrno>`,
`<system_error>` and `<execution>`. It also lets a freestanding implementation provide some hosted
functions as deleted definitions ("freestanding-deleted") so that overload resolution does not
change silently between freestanding and hosted builds. Each addition has a
`__cpp_lib_freestanding_*` feature-test macro (cppreference lists them with values 202306L to
202502L). On atomics, cppreference notes that whether a freestanding implementation supports the
always-lock-free integral types and `std::atomic_signed_lock_free` is implementation-defined.

**What the implementations deliver.** cppreference: libstdc++ had freestanding problems before GCC
13; libc++ and the MSVC STL do not support freestanding. With GCC 16.2's libstdc++ for
`arm-unknown-eabi` and `-std=c++26 -ffreestanding -fno-exceptions`, a one-line test per header on
Compiler Explorer gave:

| Result | Headers |
|---|---|
| compiles | `<array>`, `<optional>`, `<span>`, `<string_view>`, `<expected>`, `<algorithm>`, `<variant>`, `<mdspan>`, `<numeric>`, `<ranges>`, `<tuple>`, `<atomic>`, `<bit>`, `<chrono>`, `<memory>`, `<functional>`, `<cstring>` |
| `#error "This header is not available in freestanding mode."` | `<vector>`, `<string>`, `<cmath>`, `<charconv>`, `<format>`, `<print>`, `<iostream>`, `<random>`, `<system_error>` |
| other compile errors | `<bitset>` (`__throw_logic_error` not declared), `<inplace_vector>` (`__container_compatible_range` not declared); `<inplace_vector>` compiles in the same toolchain without `-ffreestanding` |

So "freestanding" in the standard and `-ffreestanding` in GCC are two different things: the flag
selects libstdc++'s freestanding subset, which in GCC 16.2 is both larger than C++23 requires in
some places and smaller than the C++26 draft in others. Test each header the code needs with the
exact toolchain.

**Which mode to build in.** `-ffreestanding` is for code that must not depend on any C library: a
bootloader, a kernel, the C library itself, a startup file. Application firmware on a
microcontroller is normally built in the toolchain's ordinary mode against a small C library
(newlib-nano or picolibc, section 5), with its own startup code and `-fno-exceptions -fno-rtti`.
Third-party embedded libraries assume that mode: ETL 20.49.0 does not compile with GCC 16.2 and
`-ffreestanding`, because `etl/limits.h` includes `<math.h>`, which libstdc++ maps to `<cmath>`,
which is not available in freestanding mode (section 7).

## 2. The switches

| Switch | What it does (GCC 16.2 manual unless noted) |
|---|---|
| `-ffreestanding` | "Assert that compilation targets a freestanding environment. This implies `-fno-builtin`"; `main` is not special; `__STDC_HOSTED__` is 0 |
| `-fno-builtin` | functions such as `memcpy` and `printf` are not treated as built-ins: no inline expansion, no format checking through the built-in |
| `-nostartfiles` | no startup files (`crt0`, `crti`, `crtbegin`...); libraries as normal |
| `-nodefaultlibs` | no standard libraries; startup files as normal |
| `-nolibc` | no C library, but startup files, `libgcc` and the language support libraries stay: "intended for bare-board targets when there is indeed no C library available" |
| `-nostdlib` | neither. "The compiler may generate calls to `memcmp`, `memset`, `memcpy` and `memmove`" and these "should be supplied through some other mechanism"; "you should usually specify `-lgcc` as well" |
| `-nostdlib++` | no C++ standard library |
| `-fno-exceptions` | no exception handling; on some targets `-fexceptions` emits unwind information for every function, so turning it off also shrinks data |
| `-fno-rtti` | no RTTI for classes with virtual functions; `typeid` and RTTI-dependent `dynamic_cast` stop working; exception handling still gets the type information it needs |
| `-fno-threadsafe-statics` | no calls to the ABI's guard functions around function-local statics; "slightly" smaller code, for code "that doesn't need to be thread-safe" |
| `-fuse-cxa-atexit` | registers static destructors with `__cxa_atexit` instead of `atexit`; the Compiler Explorer Arm toolchain is configured with `--enable-__cxa_atexit`, and `-fno-use-cxa-atexit` switches to `atexit` |
| `-fno-c++-static-destructors` (Clang only) | Clang command-line reference: same as `-fc++-static-destructors=none`, so no static destructor is registered. GCC 16.2 rejects the option |
| `--specs=nano.specs` (newlib) | links `libc_nano`, `libstdc++_nano` and `libsupc++_nano` instead of the full libraries and uses newlib-nano's headers (`libgloss/arm/elf-nano.specs`) |
| `--specs=nosys.specs` | adds `libnosys`: system-call stubs that fail, enough to link |
| `--specs=rdimon.specs` | links newlib's semihosting system calls (`librdimon`); I/O goes to the debugger (`debug-test-and-emulation.md`) |

The spec files come with newlib's `libgloss`; check that the toolchain in use ships them and which
library variants it was built with (`arm-none-eabi-gcc -print-multi-lib` lists the variants).

## 3. What the compiler expects someone to provide

Undefined symbols in object files built for `-mcpu=cortex-m4 -mthumb -std=c++23 -O2` by ARM GCC 16.2
(`nm -u -C`), for a translation unit with a global object that has a destructor, a function-local
static with a dynamic initialiser, a class with virtual functions and `new`/`delete`:

```text
default flags                     -fno-exceptions -fno-rtti
U Logger::Logger()                U Logger::Logger()
U Logger::~Logger()               U Logger::~Logger()
U vtable for __cxxabiv1::__class_type_info
U vtable for __cxxabiv1::__si_class_type_info
U operator delete(void*, unsigned int)   U operator delete(void*, unsigned int)
U operator new(unsigned int)      U operator new(unsigned int)
U __aeabi_atexit                  U __aeabi_atexit
U __aeabi_unwind_cpp_pr1
U __cxa_end_cleanup
U __cxa_guard_abort
U __cxa_guard_acquire             U __cxa_guard_acquire
U __cxa_guard_release             U __cxa_guard_release
U __dso_handle                    U __dso_handle
U __gxx_personality_v0
```

| Symbol | Referenced by | Provided normally by | Without the normal libraries |
|---|---|---|---|
| `memcpy`, `memmove`, `memset`, `memcmp` | any code: GCC may turn a loop or a structure copy into a call (GCC manual, "Standards": "GCC requires the freestanding environment provide" them) | the C library | write them, and compile them so they do not call themselves (section 4) |
| `__aeabi_*` helpers and similar | operations the core cannot do in one instruction: 64-bit shifts on Cortex-M0+ (`__aeabi_llsl` seen), division on cores without a divide instruction (`__aeabi_uidiv` seen on Cortex-M0+), soft floating point | `libgcc` (GCC), `compiler-rt` (Clang) | link `-lgcc` after `-nostdlib`, built for the same architecture |
| `operator new`, `operator delete` | new-expressions; **`operator delete` also by every class with a virtual destructor** (its deleting destructor), even if nothing is ever allocated | libsupc++ / libstdc++ | leave `new` undefined so any use fails to link; define `delete` |
| `__cxa_pure_virtual` | the vtable of an abstract class, in the slot of each pure virtual function | libsupc++ | define it to stop. GCC 16.2 references it **weakly** (`nm` shows `w`), so a link without a definition succeeds and a call jumps to address 0; Clang 23.1 references it strongly |
| `__cxa_guard_acquire`, `__cxa_guard_release` (`__cxa_guard_abort` with exceptions) | function-local statics with dynamic initialisation | libsupc++ | `-fno-threadsafe-statics`, or better no such statics (`constinit` globals instead). The Arm ABI's guard variable is a 4-byte word whose bit 0 means "initialised" (CPPABI32 4.2.3), not the generic 8-byte guard |
| `__aeabi_atexit` (GCC on Arm EABI), `__cxa_atexit` (Clang, other targets), `__dso_handle` | namespace-scope objects with non-trivial destructors | the C library and `crtbegin.o` | firmware that never exits: a no-op registration; or Clang's `-fno-c++-static-destructors`. `__aeabi_atexit(object, destroyer, dso)` takes its first two arguments in the opposite order to `__cxa_atexit(destroyer, object, dso)` (CPPABI32 4.2.2.3) |
| `__gxx_personality_v0`, `__aeabi_unwind_cpp_pr*`, `__cxa_end_cleanup` | exception handling | libsupc++ and the unwinder | gone with `-fno-exceptions` |
| `vtable for __cxxabiv1::__class_type_info` | RTTI of polymorphic classes | libsupc++ | gone with `-fno-rtti` |
| `__atomic_fetch_add_4`, `__atomic_test_and_set`, `__atomic_load_8`... | atomic operations the core cannot do lock-free (`registers-and-interrupts.md`, section 6) | libatomic, if the toolchain has one for the target (the Compiler Explorer build was configured with `--disable-libatomic`) | avoid them: use only lock-free operations, or a critical section |

The Itanium C++ ABI describes these hooks: `__cxa_pure_virtual` is called only when a non-overridden
pure virtual function is called, which is undefined behaviour, and "it is expected that it will
terminate the program" (3.2.6); `__cxa_guard_*` (3.3.3); `__cxa_atexit`, `__cxa_finalize` and the
hidden `__dso_handle` the linker or `crtbegin.o` defines (3.3.6.3). Names that begin with two
underscores are reserved to the implementation: in a program linked with `-nostdlib`, the program is
that part of the implementation, and these definitions are the one place where it should define such
names.

## 4. A run-time support file

A program linked with `-nostdlib -nostartfiles` (no C library, no libsupc++, no `crtbegin.o`) and
built with `-fno-exceptions -fno-rtti` needs exactly the hooks below. Linked on ARM GCC 16.2 with
`startup.cpp` and `cortex-m4.ld` (`startup-and-linker-scripts.md`) and a test program that has an
abstract base class, a derived class and a global object whose destructor has an observable effect:
without this file the link fails with

```text
undefined reference to `operator delete(void*, unsigned int)'
undefined reference to `__dso_handle'
undefined reference to `__aeabi_atexit'
```

and with it the link succeeds and `nm -u` on the executable prints nothing.

```cpp
// C++20
// cxx_runtime.cpp: the run-time hooks a bare-metal C++ program needs when it is linked with
// -nostdlib (no libsupc++, no C library) and built with -fno-exceptions -fno-rtti.
// These names are reserved to the implementation; here the program is the implementation.
#include <cstddef>
#include <new>

namespace {

[[noreturn]] void halt_forever() {
    for (;;) {
        // Park here; a debugger shows the caller in the backtrace.
    }
}

}  // namespace

extern "C" {

// Placed in the vtable slot of every pure virtual function. Calling one is undefined
// behaviour ([class.abstract]); the Itanium ABI expects the hook to terminate.
// GCC 16.2 references it weakly, so without this definition the link succeeds and a call
// jumps to address 0.
[[noreturn]] void __cxa_pure_virtual() { halt_forever(); }

// Firmware does not return from its main function, so destructors of objects with static
// storage duration are never run: registering them is a no-op. GCC on Arm EABI calls
// __aeabi_atexit; Clang and other targets call __cxa_atexit.
int __aeabi_atexit(void* /*object*/, void (* /*destroyer*/)(void*), void* /*dso*/) { return 0; }
int __cxa_atexit(void (* /*destroyer*/)(void*), void* /*object*/, void* /*dso*/) { return 0; }

// Normally defined by crtbegin.o, which -nostartfiles leaves out.
void* __dso_handle = nullptr;

}  // extern "C"

// There is no heap. Leaving operator new undefined turns every use into a link error.
// A virtual destructor still references operator delete (the deleting destructor), so these
// must exist; they are never reached without a matching new.
void operator delete(void* /*pointer*/) noexcept { halt_forever(); }
void operator delete(void* /*pointer*/, std::size_t /*size*/) noexcept { halt_forever(); }
```

Notes on the observations behind it:

- A destructor whose only effect is on the object itself does not need registering: in the test, GCC
  16.2 removed the registration of a global whose destructor only reset a member, and kept it once
  the destructor wrote a `volatile` object.
- A class with a `constexpr`-constructible state and a vtable (the derived sensor class in the test)
  was constant-initialised into `.data` with its vtable pointer; no constructor ran from
  `.init_array`.
- When no `halt` is acceptable (a product that must recover), make the hooks record the fault and
  reset the device through the vendor's reset mechanism instead of spinning.

## 5. The `memset` that calls itself

GCC recognises copy and fill loops and replaces them with calls to `memcpy` and `memset`. Inside the
definition of `memset` itself, that replacement is a call to the function being defined. ARM GCC
16.2, `-O2 -mcpu=cortex-m4 -mthumb`, for a byte loop in a function named `memset` and a zeroing loop
in another function:

```text
without -ffreestanding                with -ffreestanding, or -fno-tree-loop-distribute-patterns
my_zero:                              my_zero:  (a store loop)
        b       memset                memset:   (a store loop)
memset:
        b       memset                 <- endless recursion
```

- Compile the files that define `memcpy`, `memset`, `memmove` and `memcmp` with `-ffreestanding` or
  `-fno-tree-loop-distribute-patterns`, and read their assembly once per toolchain upgrade.
- The reset handler's copy and zero loops became calls to `memcpy` and `memset` at `-O2` without
  `-ffreestanding` (three calls in the test); at `-Os`, and with `-ffreestanding`, they stayed
  loops. Either is correct as long as the called functions exist and do not use `.data` or `.bss`
  before those are initialised.
- The GCC manual still says a freestanding environment must provide the four functions, so
  `-ffreestanding` reduces the cases but is not a promise that no call is generated.

## 6. The C library

| Library | Version checked | What it is (its own documentation) | Notes for C++ firmware |
|---|---|---|---|
| newlib | 4.6.0, 2026-01-23 (sourceware.org/pub/newlib) | the C library of most `arm-none-eabi` GCC distributions | system calls through `libgloss` stubs: `_sbrk` grows the heap from the linker symbol `end`, `_write` and friends for I/O |
| newlib-nano | configure options of newlib (`--enable-newlib-nano-malloc`, `--enable-newlib-nano-formatted-io`) | smaller `malloc` and formatted I/O "for small systems" | the nano formatted I/O leaves floating-point formatting out unless the link requests `_printf_float` or `_scanf_float` (`-u _printf_float`); selected with `--specs=nano.specs` |
| picolibc | 1.8.12, 2026-08-01 | "a C library designed for... small embedded systems with limited RAM", blended from newlib and AVR Libc; BSD-style licences | Zephyr 4.5.0 selects it by default where supported (`lib/libc/Kconfig`: `default PICOLIBC`) |

- Every C library function that the firmware calls brings its dependencies: `printf` brings the
  formatted-output engine, which with full newlib brings floating-point conversion, `malloc`
  (through buffered streams) and `_sbrk`. Read the map file after adding a call
  (`size-and-determinism.md`).
- System-call stubs that "succeed" silently hide errors. Implement `_write` on the debug UART or
  RTT, and let the others fail.
- `malloc` through `_sbrk` grows towards the stack with no check unless `_sbrk` compares against a
  limit. With no heap planned, make `_sbrk` fail (or leave it undefined so the link shows who needs
  it).

## 7. Library facilities without a heap

**Allocation-free by specification** (usable on a heapless target when the header is available in
the toolchain's mode): `std::array`, `std::span`, `std::string_view`, `std::optional`,
`std::variant`, `std::expected` (C++23), `std::tuple`, `std::bitset` (not its `to_string`), the type
traits, `<bit>`, `<limits>`, `std::atomic` for lock-free types, `std::function_ref` (C++26 draft:
"does not copy or own the target and never allocates memory", cppreference), `std::inplace_vector`
(C++26 draft; fixed capacity in the object), most of `<algorithm>`.

**May allocate**: `std::stable_sort`, `std::stable_partition` and `std::inplace_merge` (they try to
allocate a temporary buffer and fall back to a slower algorithm, cppreference), `std::function` and
`std::move_only_function` for callables that do not fit their internal buffer, every standard
container except `std::array` and `std::inplace_vector`, `std::string` beyond its small-string
buffer, `std::shared_ptr`/`std::make_shared`, `std::any`, `<regex>`, `<iostream>`, `std::format` (it
returns a `std::string`), and throwing an exception (the exception object is allocated at run time).

**Prove it**: link without `operator new` (section 4), so a use anywhere is a link error that names
the caller; on the host, run the unit tests with a counting `operator new`
(`.claude/skills/cpp-memory-allocators/SKILL.md`).

**With `-fno-exceptions`**, a library function that reports failure by throwing ends the program
instead (`.claude/rules/cpp/error-handling.md`): `.at()`, `std::optional::value()` and
`std::expected::value()` on the wrong state are aborts, not errors. Check before the call.

### The Embedded Template Library (ETL)

ETL (github.com/ETLCPP/etl, MIT licence, release 20.49.0 of 2026-09-08) describes itself as "not
intended as a full replacement for the C++ Standard Template Library (STL), but rather as a
complementary solution tailored specifically for embedded systems": containers "with fixed or
maximum sizes defined at compile-time", APIs close to the standard library, "compatible with any
compiler that supports C++03 or later", no dynamic allocation ("the heap is never used"), no RTTI
required. Its scope is the standard containers and algorithms with fixed capacity plus embedded
utilities (circular buffers, intrusive containers, state machines, CRCs and more; the full list is
on etlcpp.com).

```cpp
// C++20
// Fixed-capacity containers from the Embedded Template Library: storage is inside the object.
#include <cstdint>
#include <etl/circular_buffer.h>
#include <etl/string.h>
#include <etl/vector.h>

struct Sample {
    std::uint32_t timestamp;
    std::int16_t value;
};

etl::vector<Sample, 32> pending;            // capacity fixed at compile time
etl::circular_buffer<std::uint8_t, 64> rx;  // overwrites the oldest element when full
etl::string<16> label = "sensor-1";

[[nodiscard]] bool record(std::uint32_t now, std::int16_t value) {
    if (pending.full()) {
        return false;   // the caller decides what a full buffer means; nothing allocates
    }
    pending.push_back(Sample{now, value});
    return true;
}

int main() {
    std::uint32_t dropped = 0;   // a full buffer is counted, not ignored
    for (std::uint32_t i = 0; i < 70; ++i) {
        rx.push(static_cast<std::uint8_t>(i));
        if (!record(i, static_cast<std::int16_t>(i))) {
            ++dropped;
        }
    }
    const bool ok = pending.size() == 32 && dropped == 38 && rx.size() == 64 && rx.front() == 6 &&
                    label.size() == 8 && label.capacity() == 16;
    return ok ? 0 : 1;
}
```

Compiled and run with ETL 20.49.0 on GCC 16.2 and Clang 23.1 (x86-64), and under ASan and UBSan;
compiled for Cortex-M4 with ARM GCC 16.2 (`-fno-exceptions -fno-rtti`, without `-ffreestanding`),
where `nm -u` lists only `__aeabi_atexit` and `__dso_handle`: the global containers have destructors
(section 3). With `-ffreestanding` the same file fails in `etl/limits.h` as described in section 1.

Pigweed (pigweed.googlesource.com, Apache-2.0) is the other large C++ collection for
microcontrollers: "an open source collection of embedded-targeted libraries" for "small-footprint
MMU-less 32-bit microcontrollers", in modules such as `pw_containers`, `pw_span`, `pw_status` and
`pw_result`, `pw_log` and `pw_tokenizer`, `pw_rpc`, `pw_unit_test`, `pw_assert`, `pw_sync` and
`pw_thread` (with FreeRTOS, Zephyr and host backends). Its style guide requires that its C++ code
"must compile with `-std=c++17` in Clang and GCC". It builds with Bazel, GN or CMake.

## Sources

- cppreference: "Freestanding and hosted implementations" (`cpp/freestanding`), `stable_sort`,
  `function_ref`, `language/cv`. N4950 (C++23) [compliance], [basic.start.main]; eel.is C++26 draft
  [compliance].
- GCC 16.2 manual: Standards; C Dialect Options (`-ffreestanding`, `-fno-builtin`); Link Options
  (`-nostartfiles`, `-nodefaultlibs`, `-nolibc`, `-nostdlib`, `-nostdlib++`); C++ Dialect Options
  (`-fno-threadsafe-statics`, `-fuse-cxa-atexit`, `-fno-rtti`); Code Gen Options (`-fexceptions`);
  `__atomic` Builtins.
- Clang command-line reference (`-fc++-static-destructors`).
- Itanium C++ ABI 2.8, 3.2.6, 3.2.7, 3.3.3, 3.3.6 (itanium-cxx-abi.github.io); Arm CPPABI32 2026Q3,
  4.1, 4.2.2.3, 4.2.3 (github.com/ARM-software/abi-aa).
- newlib: sourceware.org/pub/newlib (release list), `newlib/README` (configure options),
  `libgloss/arm/elf-nano.specs`, `libgloss/libnosys/nosys.specs`, `libgloss/arm/elf-rdimon.specs`,
  `newlib/libc/sys/arm/syscalls.c` (`_sbrk`).
- picolibc README and release 1.8.12; Zephyr v4.5.0 `lib/libc/Kconfig`.
- ETL README and release 20.49.0; Pigweed README, licence and C++ style guide.
- Compiler Explorer runs, 2026-11-30: ARM GCC 16.2.0 (`armug1620`), Clang 23.1 (`clang2310`), GCC
  16.2 (`g162`), MSVC 19.51.
