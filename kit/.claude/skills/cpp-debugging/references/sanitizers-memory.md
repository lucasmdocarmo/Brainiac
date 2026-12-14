# Memory sanitizers: ASan, LSan, MSan, HWASan, MTE, GWP-ASan, MSVC, Valgrind

How each tool finds a memory error, what it cannot see, what it costs, and the options that matter.
Undefined behaviour, data races, real-time violations and library assertion modes are in
`sanitizers-ub-threads-realtime.md`. Everything was checked on 2026-11-27 against the Clang 23.1 and
GCC 16.2 documentation, the sanitizer run-time sources, Microsoft's documentation and the Valgrind
3.28 manual (sources at the end). The programs were compiled without warnings on GCC 16.2, Clang 23.1
(libstdc++ 15 and libc++ 23) and MSVC 19.51 and run; each stated report was then reproduced on Compiler
Explorer with the flags shown.

## 1. Which tool for which defect

| Defect | Tool that finds it | Tool that does not |
|---|---|---|
| Out-of-bounds access on heap, stack or globals | ASan, HWASan | Memcheck sees heap only: its FAQ states it does no bounds checking on global or stack arrays |
| Use after free, double free, mismatched `new[]`/`delete` | ASan, HWASan, Memcheck, GWP-ASan (sampled) | MSan |
| Use after return, use after scope | ASan, HWASan | Memcheck |
| Access inside a container's capacity but beyond its size | ASan with an annotated container (section 2.5) | everything else |
| Read of uninitialised memory | MSan (Clang only), Memcheck | ASan, HWASan |
| Leak | LSan (inside ASan or alone), Memcheck | MSan, TSan |
| Order of dynamic initialisation across translation units | ASan with `check_initialization_order=1` | everything else |
| One global variable defined in two modules | ASan (`detect_odr_violation`), GCC `-Wodr` with LTO for types | |
| Heap error in a production process | GWP-ASan, MTE on AArch64 hardware that has it | ASan, HWASan, MSan: their documentation says not to link them into production executables |

Cost as stated by the tools' own documentation (not measured here; measure on your test suite):

| Tool | Time | Memory | Source |
|---|---|---|---|
| ASan | "typical slowdown" 2x | more than native, depends on allocation sizes; stack up to 3x | Clang 23.1 AddressSanitizer |
| HWASan | not stated | shadow is 1/TG of memory (TG, the tagging granularity, is 16 or 64 bytes) plus alignment of every object to TG | Clang 23.1 HWASan design |
| MSan | "typical slowdown" 3x; origin tracking 1.5x to 2x on top | 2x, 3x with origin tracking | Clang 23.1 MemorySanitizer |
| LSan alone | "almost no" overhead until the check at exit | | Clang 23.1 LeakSanitizer |
| GWP-ASan (LLVM) | "very low"; no figure | about 40 KiB per process at default settings | LLVM 23.1 GWP-ASan |
| Memcheck | "20 to 30 times" slower | "a lot more memory" | Valgrind quick start |

None of these builds is a latency measurement. A sanitizer build changes instruction counts, cache
footprint, allocator and stack layout; use it to find defects and use the release build, unmodified,
to measure (`.claude/skills/low-latency-hpc-engineering/SKILL.md`).

## 2. AddressSanitizer

### 2.1 How it works

The mechanism explains both the reports and the blind spots.

- **Shadow memory.** One shadow byte describes eight bytes of application memory. On x86-64 Linux
  the shadow address is `(address >> 3) + 0x7fff8000`. A shadow value of 0 means all eight bytes are
  addressable, 1 to 7 means only that many leading bytes are, and a negative value means none is and
  encodes why (heap redzone, freed, stack redzone, and so on). Every load and store the compiler can
  see is preceded by a check of the shadow byte.
- **Redzones.** The allocator places poisoned bytes around each heap block (at least 16 bytes, option
  `redzone`), the compiler places them between stack variables and around globals. An overflow is
  reported when it lands in a redzone. An access that jumps over the redzone into another live object
  is **not** reported: ASan checks that the address is addressable, not that it belongs to the object
  the pointer came from.
- **Quarantine.** `free` poisons the block and holds it in a queue (option `quarantine_size_mb`)
  before reuse. A use after free is reported while the block is in quarantine. After it has been
  reused the access looks valid.
- **Fake stack.** For use after return, locals of instrumented functions live in heap-like fake
  frames that are poisoned when the function returns (section 2.4).
- **Interceptors.** `memcpy`, `strlen`, `read` and many other libc functions are replaced by
  checking versions, so a bad range passed to uninstrumented code is still seen at the call.

Consequences: code that was not compiled with `-fsanitize=address` (a prebuilt library, inline
assembly, a JIT) is checked only at intercepted calls; a custom allocator that carves a large block
hides every object inside it unless it poisons what it has not handed out
(`.claude/skills/cpp-memory-allocators/references/writing-allocators.md`).

### 2.2 Building

```bash
# not executed here; flags as in the GCC 16.2 and Clang 23.1 manuals
g++     -std=c++20 -O1 -g -fsanitize=address -fno-omit-frame-pointer -fno-optimize-sibling-calls app.cpp
clang++ -std=c++20 -O1 -g -fsanitize=address -fno-omit-frame-pointer -fno-optimize-sibling-calls app.cpp
```

- Compile **and link** with the flag, using the compiler driver for the link.
- `-O1` is what both manuals suggest: reasonable speed, little inlining. `-fno-omit-frame-pointer`
  makes the fast unwinder work; `-fno-optimize-sibling-calls` keeps tail callers in the trace.
- Both manuals warn against `-Wl,-z,defs` for shared libraries (the run-time is not linked into
  them) and Clang's lists static linking as unsupported.
- GCC: `-fsanitize=address` cannot be combined with `-fsanitize=thread` or `-fsanitize=hwaddress`.
  It can be combined with `-fsanitize=undefined`.
- GCC's manual recommends against `-Werror` together with sanitizers, because instrumentation
  increases false `-Wmaybe-uninitialized` warnings. Keep `-Werror` on the normal build.
- ASan maps (does not reserve) more than 16 TiB of address space on 64-bit targets, so a virtual
  memory limit such as `ulimit -v` makes the program fail at start-up.

**The optimiser runs first.** A defect the optimiser removes is not reported. While this file was
written, a `malloc`/`free`/`free` sequence was deleted whole at `-O1` by both compilers, a read from
an all-zero internal array was folded to a constant, and Clang kept a local in a register so that
its use after scope disappeared. If a test is meant to prove that ASan catches something, make the
data flow opaque (as below) or build that test at `-O0`.

### 2.3 What the reports look like

One program, one defect per argument. Without an argument it does nothing wrong.

<!-- test: gcc | -O1 -g -fsanitize=address -fno-omit-frame-pointer | args heap-overflow | expect /heap-buffer-overflow/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=address -fno-omit-frame-pointer | args heap-overflow | expect /heap-buffer-overflow/ | exit nonzero -->
<!-- test: gcc | -O1 -g -fsanitize=address -fno-omit-frame-pointer | args use-after-free | expect /heap-use-after-free/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=address -fno-omit-frame-pointer | args use-after-free | expect /heap-use-after-free/ | exit nonzero -->
<!-- test: gcc | -O1 -g -fsanitize=address -fno-omit-frame-pointer | args global-overflow | expect /global-buffer-overflow/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=address -fno-omit-frame-pointer | args global-overflow | expect /global-buffer-overflow/ | exit nonzero -->
<!-- test: gcc | -O1 -g -fsanitize=address -fno-omit-frame-pointer | args stack-overflow | expect /stack-buffer-overflow/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=address -fno-omit-frame-pointer | args stack-overflow | expect /stack-buffer-overflow/ | exit nonzero -->
<!-- test: gcc | -O1 -g -fsanitize=address -fno-omit-frame-pointer | args use-after-scope | expect /stack-use-after-scope/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=address -fno-omit-frame-pointer | args use-after-scope | expect /stack-use-after-scope/ | exit nonzero -->
<!-- test: gcc | -O1 -g -fsanitize=address -fno-omit-frame-pointer | args use-after-return | expect /stack-use-after-return/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=address -fno-omit-frame-pointer | args use-after-return | expect /stack-use-after-return/ | exit nonzero -->
<!-- test: gcc | -O1 -g -fsanitize=address -fno-omit-frame-pointer | args use-after-return | env ASAN_OPTIONS=detect_stack_use_after_return=0 | exit 8 -->
<!-- test: gcc | -O1 -g -fsanitize=address -fno-omit-frame-pointer | args container-overflow | exit nonzero -->
<!-- test: gcc | -O1 -g -fsanitize=address -fno-omit-frame-pointer -D_GLIBCXX_SANITIZE_VECTOR | args container-overflow | expect /container-overflow/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=address -fno-omit-frame-pointer -D_GLIBCXX_SANITIZE_VECTOR | args container-overflow | expect /container-overflow/ | exit nonzero -->
<!-- test: libcxx | -O1 -g -fsanitize=address -fno-omit-frame-pointer | args container-overflow | expect /container-overflow/ | exit nonzero -->
<!-- test: gcc | -O1 -g -fsanitize=address -fno-omit-frame-pointer | args leak | expect /LeakSanitizer: detected memory leaks/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=address -fno-omit-frame-pointer | args leak | expect /LeakSanitizer: detected memory leaks/ | exit nonzero -->
<!-- test: gcc | -O1 -g -fsanitize=address -fno-omit-frame-pointer | exit 0 -->
<!-- test: clang | -O1 -g -fsanitize=address -fno-omit-frame-pointer | exit 0 -->
```cpp
// C++20
// One defect per argument. With no argument the program does nothing wrong.
#include <cstdio>
#include <string_view>
#include <vector>

#if defined(_MSC_VER) && !defined(__clang__)
#  define NOINLINE __declspec(noinline)
#else
#  define NOINLINE [[gnu::noinline]]
#endif

// External linkage and non-const, so that the optimiser cannot fold the reads away.
int global_table[8] = {1, 2, 3, 4, 5, 6, 7, 8};
const int* published_address = nullptr;
int* leaked_block = nullptr;

namespace {

// NOINLINE keeps one frame per defect in the report.
NOINLINE int heap_overflow(int index) {
    auto* values = new int[8]{};
    const int result = values[index];  // index 8 is one element past the end
    delete[] values;
    return result;
}

NOINLINE int heap_use_after_free(int seed) {
    auto* value = new int{seed};
    delete value;
    return *value;
}

NOINLINE int global_overflow(int index) { return global_table[index]; }

NOINLINE int stack_overflow(int index) {
    int local[8];
    for (int i = 0; i < 8; ++i) local[i] = index + i;
    return local[index];
}

NOINLINE void publish(const int* address) { published_address = address; }

NOINLINE int stack_use_after_scope(int seed) {
    {
        int inner = seed;
        publish(&inner);  // the address escapes, so the variable lives in memory
    }
    return *published_address;
}

NOINLINE void publish_local(int seed) {
    int local = seed;
    publish(&local);
}

NOINLINE int stack_use_after_return(int seed) {
    publish_local(seed);
    return *published_address;
}

NOINLINE int container_overflow(int seed) {
    std::vector<int> values;
    values.reserve(8);
    values.push_back(seed);
    return values.data()[4];  // inside the capacity, outside the size
}

NOINLINE void allocate_block(int seed) {
    leaked_block = new int[100]{};
    leaked_block[0] = seed;
}

NOINLINE int leak(int seed) {
    // Each call overwrites the only pointer to the previous block.
    for (int i = 0; i < 16; ++i) allocate_block(seed + i);
    const int result = leaked_block[0] - seed - 15;
    delete[] leaked_block;
    leaked_block = nullptr;
    return result;
}

}  // namespace

int main(int argc, char** argv) {
    const std::string_view which = argc > 1 ? argv[1] : "";
    volatile int eight = 8;  // not a compile-time constant
    if (which == "heap-overflow") return heap_overflow(eight);
    if (which == "use-after-free") return heap_use_after_free(eight);
    if (which == "global-overflow") return global_overflow(eight);
    if (which == "stack-overflow") return stack_overflow(eight);
    if (which == "use-after-scope") return stack_use_after_scope(eight);
    if (which == "use-after-return") return stack_use_after_return(eight);
    if (which == "container-overflow") return container_overflow(eight);
    if (which == "leak") return leak(eight);
    std::puts("no defect selected");
    return 0;
}
```

Results on GCC 16.2 and Clang 23.1 with `-O1 -g -fsanitize=address -fno-omit-frame-pointer`:

| Argument | First line of the report | Notes |
|---|---|---|
| `heap-overflow` | `ERROR: AddressSanitizer: heap-buffer-overflow` | followed by "located 0 bytes after 32-byte region" and the allocation stack |
| `use-after-free` | `heap-use-after-free` | followed by the stack of the `delete` and of the `new` |
| `global-overflow` | `global-buffer-overflow` | names the global and where it is defined |
| `stack-overflow` | `stack-buffer-overflow` | lists the objects of the frame with their offsets |
| `use-after-scope` | `stack-use-after-scope` | |
| `use-after-return` | `stack-use-after-return` | with `ASAN_OPTIONS=detect_stack_use_after_return=0` the program returns 8 and reports nothing |
| `container-overflow` | nothing with libstdc++ by default; `container-overflow` with `-D_GLIBCXX_SANITIZE_VECTOR`, and with libc++ | section 2.5 |
| `leak` | `ERROR: LeakSanitizer: detected memory leaks` at exit | section 3; a first version that leaked a single block was not reported by GCC 16.2, because a copy of the pointer was still in a register or on the stack |

How to read a report: the first stack is the bad access; the line "is located N bytes
after/before/inside of M-byte region" places the address relative to the nearest object; then come
the stack that allocated the object and, for a use after free, the stack that freed it. Allocation
and free stacks are captured with the fast frame-pointer unwinder by default
(`fast_unwind_on_malloc=1`). A stack that stops early usually crosses code built without frame
pointers: set `fast_unwind_on_malloc=0` (slower) or rebuild that code with
`-fno-omit-frame-pointer`.

### 2.4 Use after return and use after scope

- Use after scope: `-fsanitize-address-use-after-scope`. GCC's `-fsanitize=address` enables it (and
  sets `-fstack-reuse=none`).
- Use after return needs fake frames. Clang: `-fsanitize-address-use-after-return=never|runtime|always`,
  default `runtime`, and the run-time option `detect_stack_use_after_return` is on by default on
  Linux in the current run-time. GCC 16.2 detected the case above without any option. MSVC: the
  compiler option `/fsanitize-address-use-after-return` plus `ASAN_OPTIONS=detect_stack_use_after_return=1`
  (Microsoft calls the support experimental).
- Fake frames come from a per-thread pool with a fixed maximum (`max_uar_stack_size_log`, default 20:
  about 1 MiB per size class). Code that inspects stack addresses (a conservative garbage collector,
  `alloca`-based tricks, comparing addresses of locals to detect stack direction) can misbehave with
  it, which is the reason the option can be turned off.

### 2.5 Container overflow and annotating your own containers

The bytes between `size()` and `capacity()` of a `std::vector` are allocated, so plain ASan accepts
an access to them. A container can tell ASan which part of its buffer is in use.

| Library | State |
|---|---|
| libc++ 23 | annotated when built with ASan; the example above reports `container-overflow` |
| libstdc++ 15 and 16 | `std::vector` is annotated only when `_GLIBCXX_SANITIZE_VECTOR` is defined (measured above; the libstdc++ manual lists the macro) |
| MSVC STL | `std::vector` annotated since Visual Studio 2022 17.2 and `std::string` since 17.6 under `/fsanitize=address`; `_DISABLE_VECTOR_ANNOTATION` and `_DISABLE_STRING_ANNOTATION` turn them off (Microsoft, "Error: container-overflow") |

Rules that follow from Clang's documentation of the check:

- Every translation unit and library that touches the container must agree. If one part is built
  with annotations and another is not, the result is false reports. The whole program, including
  static libraries that pass vectors across their boundary, is built the same way, or the check is
  turned off with `ASAN_OPTIONS=detect_container_overflow=0`.
- Partially poisoned objects on the stack (small-string buffers) can give false positives and false
  negatives.

Annotating a container of your own, for example a fixed-capacity buffer that a hot path uses instead
of `std::vector`:

<!-- test: gcc | -O1 -g -fsanitize=address -fno-omit-frame-pointer | args stale | expect /container-overflow/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=address -fno-omit-frame-pointer | args stale | expect /container-overflow/ | exit nonzero -->
<!-- test: libcxx | -O1 -g -fsanitize=address -fno-omit-frame-pointer | args stale | expect /container-overflow/ | exit nonzero -->
<!-- test: gcc | -O1 -g -fsanitize=address -fno-omit-frame-pointer | exit 0 -->
<!-- test: clang | -O1 -g -fsanitize=address -fno-omit-frame-pointer | exit 0 -->
```cpp
// C++20
// A fixed-capacity stack that tells AddressSanitizer which part of its buffer is in use.
#include <cstddef>
#include <cstdio>
#include <memory>
#include <string_view>

#if defined(__SANITIZE_ADDRESS__)
#  define HAS_ASAN 1
#elif defined(__has_feature)
#  if __has_feature(address_sanitizer)
#    define HAS_ASAN 1
#  endif
#endif
#if defined(HAS_ASAN) && !defined(_MSC_VER)
#  include <sanitizer/common_interface_defs.h>
#  define ANNOTATE_CONTAINER 1
#endif

class FixedStack {
public:
    explicit FixedStack(std::size_t capacity)
        : data_(std::make_unique<int[]>(capacity)), capacity_(capacity) {
        annotate(capacity_, 0);  // nothing is in use yet
    }
    ~FixedStack() { annotate(size_, capacity_); }  // make the block addressable before it is freed
    FixedStack(const FixedStack&) = delete;
    FixedStack& operator=(const FixedStack&) = delete;

    [[nodiscard]] bool push(int value) {
        if (size_ == capacity_) return false;
        annotate(size_, size_ + 1);
        data_[size_++] = value;
        return true;
    }
    void pop() {
        if (size_ == 0) return;
        annotate(size_, size_ - 1);
        --size_;
    }
    [[nodiscard]] std::size_t size() const { return size_; }
    [[nodiscard]] const int* data() const { return data_.get(); }

private:
    // [data, data + old_size) was in use; [data, data + new_size) is in use from now on.
    void annotate(std::size_t old_size, std::size_t new_size) {
#if defined(ANNOTATE_CONTAINER)
        __sanitizer_annotate_contiguous_container(data_.get(), data_.get() + capacity_,
                                                  data_.get() + old_size, data_.get() + new_size);
#else
        static_cast<void>(old_size);
        static_cast<void>(new_size);
#endif
    }

    std::unique_ptr<int[]> data_;
    std::size_t capacity_;
    std::size_t size_ = 0;
};

int main(int argc, char** argv) {
    FixedStack stack(16);
    if (!stack.push(41) || !stack.push(42)) return 1;
    const int* top = stack.data() + stack.size() - 1;
    stack.pop();
    if (argc > 1 && std::string_view(argv[1]) == "stale") {
        return *top;  // reads an element that was popped: container-overflow under ASan
    }
    std::printf("size=%zu\n", stack.size());
    return 0;
}
```

With `stale`, GCC 16.2 and Clang 23.1 (both libraries) report `container-overflow`. The annotation
must describe the whole buffer as in use before the buffer is deallocated, and the buffer should
start on an 8-byte boundary (heap blocks do). For regions that are not one contiguous prefix, use
`__asan_poison_memory_region` and `__asan_unpoison_memory_region` from `<sanitizer/asan_interface.h>`;
the arena in `.claude/skills/cpp-memory-allocators/references/writing-allocators.md` does that.

### 2.6 Order of dynamic initialisation

A namespace-scope object with a dynamic initialiser that reads such an object from another
translation unit depends on link order. ASan can report it, at run time, with an option that is off
by default.

<!-- file: reader.cpp -->
```cpp
// C++20  (second translation unit: reader.cpp)
#include <string>

extern std::string instrument_name;                      // defined in the other translation unit
static const std::string cached_name = instrument_name;  // dynamic initialisation reads it
const std::string& cached() { return cached_name; }
```

<!-- only: none -->
<!-- test: gcc | -O1 -g | exit 139 -->
<!-- test: clang | -O1 -g | exit 139 -->
<!-- test: libcxx | -O1 -g | expect /has 0 characters/ | exit 0 -->
<!-- test: gcc | -O1 -g -fsanitize=address | env ASAN_OPTIONS=check_initialization_order=1 | expect /initialization-order-fiasco/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=address | env ASAN_OPTIONS=check_initialization_order=1 | expect /initialization-order-fiasco/ | exit nonzero -->
```cpp
// C++20  (first translation unit: defines the object and main)
#include <cstdio>
#include <string>

std::string make_name() { return std::string(40, 'x'); }
std::string instrument_name = make_name();

const std::string& cached();

int main() {
    std::printf("cached name has %zu characters\n", cached().size());
    return 0;
}
```

Built as `g++ reader.cpp main.cpp`, the initialiser in `reader.cpp` ran first on Compiler Explorer.
Without a sanitizer the program then died with `SIGSEGV` on libstdc++ (GCC 16.2, and Clang 23.1 with
libstdc++ 15): it copied a `std::string` whose constructor had not run. With libc++ 23 it printed
"cached name has 0 characters" and exited with 0, silently wrong. No compiler diagnosed anything.
Under `-fsanitize=address` with `ASAN_OPTIONS=check_initialization_order=1` GCC 16.2 and Clang 23.1
report `initialization-order-fiasco` and name `instrument_name` and the place it is defined.

- `check_initialization_order=1` reports a read of a global from another translation unit **that has
  not been initialised yet**. A program that happens to link in the lucky order is not reported.
- `strict_init_order=1` (in addition) reports any access to another translation unit's
  dynamically initialised global during initialisation, whatever the order: use it to find the
  latent cases.
- Clang documents that the check is not supported on macOS.
- The fix is a function-local static (`const std::string& name() { static const std::string n = ...; return n; }`),
  `constinit` (C++20) or `constexpr` data that needs no dynamic initialisation.

### 2.7 One-definition-rule violations

ASan registers every instrumented global at start-up and reports when the same symbol is registered
twice by different modules, which happens when an executable and a shared library (or two shared
libraries) each define it. `detect_odr_violation` is 2 by default in the current run-time: report
even when the sizes are equal; 1 reports only different sizes; 0 turns it off. A report can be
suppressed with a line `odr_violation:<name>` in the suppressions file.

That check covers **variables across modules**. It does not see two different definitions of the
same inline function or class in two translation units. For those, GCC's `-Wodr` (on by default)
reports mismatching type definitions during link-time optimisation: build with `-flto` and read the
link output. See `method-and-triage.md` section 5.

### 2.8 Run-time options

Options go in `ASAN_OPTIONS` as `name=value` separated by colons, or are compiled in by defining
`extern "C" const char* __asan_default_options()`. The environment wins. `ASAN_OPTIONS=help=1` prints
the list of the run-time actually linked, which is the authority: GCC ships its own copy of the
run-time and a default can differ from the table. Defaults below are from the LLVM sources
(`asan_flags.inc`, `sanitizer_flags.inc`) on 2026-11-27, for 64-bit Linux.

| Option | Default | Use |
|---|---|---|
| `halt_on_error` | 1 | 0 continues after an error, and only if the code was also built with `-fsanitize-recover=address`; later reports may be consequences of the first |
| `abort_on_error` | 0 | 1 calls `abort()` instead of `_exit()`, so a debugger stops there and a core can be written |
| `disable_coredump` | 1 | on 64-bit the run-time disables core dumps because of the size of the mapping; set 0 together with `abort_on_error=1` to get one (`use_madv_dontdump=1` keeps the shadow out of it) |
| `detect_leaks` | 1 | leak check at exit (section 3) |
| `detect_stack_use_after_return` | 1 | section 2.4 |
| `detect_container_overflow` | 1 | section 2.5 |
| `check_initialization_order`, `strict_init_order` | 0, 0 | section 2.6 |
| `detect_odr_violation` | 2 | section 2.7 |
| `detect_invalid_pointer_pairs` | 0 | 1 or 2 enables checks of `<`, `>` and `-` on pointers into different objects; needs `-fsanitize=pointer-compare,pointer-subtract` at compile time |
| `alloc_dealloc_mismatch` | 1 | `new[]` freed with `delete`, `malloc` with `delete` |
| `new_delete_type_mismatch` | 1 | sized `delete` with a size different from the allocation |
| `quarantine_size_mb` | -1 (the run-time picks) | larger finds older uses after free and uses more memory |
| `redzone`, `max_redzone` | 16, 2048 | larger redzones catch overflows that jump further |
| `malloc_context_size` | 30 | frames kept per allocation and free stack; ASan replaces the common default of 1 with `kDefaultMallocContextSize` (`asan_stack.h`, `asan_flags.cpp`, release/23.x) |
| `fast_unwind_on_malloc` | 1 | 0 uses the slow unwinder for allocation stacks |
| `strict_string_checks` | 0 | 1 checks that string arguments are terminated |
| `symbolize`, `external_symbolizer_path` | 1, unset | the run-time looks for `llvm-symbolizer` in `PATH`; `ASAN_SYMBOLIZER_PATH` names it |
| `log_path` | stderr | `log_path=/var/tmp/asan` writes `asan.<pid>` files, which matters for daemons and forked children |
| `suppressions` | unset | file of `interceptor_via_fun:`, `interceptor_via_lib:`, `odr_violation:` lines; for reports in code that was **not** recompiled |
| `exitcode` | 1 | exit status after a report |
| `handle_segv`, `handle_abort` | 1, 0 | the run-time installs a `SIGSEGV` handler to print a report; set 0 if the program needs its own |

LSan and UBSan options are read from `LSAN_OPTIONS` and `UBSAN_OPTIONS` even when those tools run
inside an ASan build (Clang 23.1 documentation).

### 2.9 Silencing one place

In order of preference:

1. Fix it. Both manuals state that ASan is not expected to produce false positives.
2. `__attribute__((no_sanitize("address")))` on one function (GCC and Clang) when the access is
   intended, such as a stack scanner. A `no_sanitize` function is not inlined into a sanitized one,
   and combining the attribute with `always_inline` is documented as unsupported.
3. A special case list at compile time, `-fsanitize-ignorelist=file` (Clang), with `src:`, `fun:`,
   `global:`, `type:` entries; `=init` on an entry suppresses only initialisation-order reports.
4. Run-time suppressions (table above) only for code that was not recompiled.

### 2.10 With a debugger and with core files

- Break before the report is printed: `break __asan::ReportGenericError`. Break after it:
  `break __sanitizer::Die`, or run with `ASAN_OPTIONS=abort_on_error=1`.
- In GDB, `call (void)__asan_describe_address(ptr)` prints what ASan knows about an address (the
  sanitizer wiki suggests `set overload-resolution off` first).
- For a core file: `ASAN_OPTIONS=abort_on_error=1:disable_coredump=0`, and the usual core settings
  (`core-dumps-and-debug-info.md`).
- ASan and `rr` work together; see `gdb-and-rr.md`.

## 3. LeakSanitizer

LSan runs at process exit: it stops the threads, scans globals, stacks, registers and thread-local
storage for values that look like pointers into live heap blocks, and reports the blocks nothing
points to ("direct leak") and the blocks reachable only from those ("indirect leak").

- Inside ASan it is on by default on Linux. Stand-alone: link with `-fsanitize=leak` (GCC and
  Clang); GCC's manual notes the option matters only at link time and cannot be combined with
  `-fsanitize=thread`. Clang lists Linux, macOS, Android, Fuchsia and NetBSD as supported.
- It scans conservatively: an integer that happens to equal a block's address hides a leak, and a
  pointer stored in a form LSan does not recognise (compressed, XOR-ed, offset outside the block)
  makes a live block look leaked.
- Memory that is still reachable at exit is not reported. Growth that is reachable (a cache without a
  bound, a queue nobody drains) is not a leak in this sense and needs a heap profiler
  (`.claude/skills/cpp-memory-allocators/references/review-checklist.md`).
- A process that exits through `_exit` or is killed does not run the check. Call
  `__lsan_do_recoverable_leak_check()` (from `<sanitizer/lsan_interface.h>`) at a quiet point of a
  long-running service to get reports without stopping it.
- Suppress a known third-party leak with `LSAN_OPTIONS=suppressions=file` and lines `leak:<pattern>`;
  the pattern is matched against function, file and library names of the allocation stack.
  `__lsan::ScopedDisabler` and `__lsan_ignore_object` mark intentional never-freed objects in code.
- LSan stops and inspects the threads through `ptrace`. Its run-time prints two hints when that
  fails: it does not work when the process is already traced (under `strace` or a debugger), and it
  needs the Yama `ptrace_scope` restriction to allow it. Under a debugger set
  `ASAN_OPTIONS=detect_leaks=0`; a kernel setting is the administrator's to change.

## 4. MemorySanitizer

MSan keeps one shadow bit per application bit that says "initialised or not", propagates it through
copies and arithmetic, and reports only when an uninitialised value decides something: a conditional
branch, a pointer dereference, a function argument or return value (`-fno-sanitize-memory-param-retval` turns that check off), or a
libc call. Copying uninitialised bytes is not an error, which is why it has far fewer false reports
than an eager check would.

<!-- only: gcc clang libcxx msvc -->
<!-- test: clang | -O1 -g -fsanitize=memory -fsanitize-memory-track-origins -fno-omit-frame-pointer | args partial | expect /MemorySanitizer: use-of-uninitialized-value/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=memory -fsanitize-memory-track-origins -fno-omit-frame-pointer | exit 0 -->
```cpp
// C++20
// A field that is initialised on one path only. MemorySanitizer reports the branch that uses it.
#include <cstdio>
#include <memory>

#if defined(_MSC_VER) && !defined(__clang__)
#  define NOINLINE __declspec(noinline)
#else
#  define NOINLINE [[gnu::noinline]]
#endif

struct Quote {
    int bid;
    int ask;
    int flags;
};

NOINLINE void fill(Quote& quote, bool with_flags) {
    quote.bid = 100;
    quote.ask = 101;
    if (with_flags) quote.flags = 0;
}

int main(int argc, char**) {
    // new Quote leaves the members indeterminate; that is the defect being shown.
    const std::unique_ptr<Quote> quote(new Quote);
    fill(*quote, argc == 1);
    if (quote->flags != 0) std::puts("flagged");
    std::printf("spread=%d\n", quote->ask - quote->bid);
    return 0;
}
```

With one extra argument, Clang 23.1 with `-fsanitize=memory -fsanitize-memory-track-origins` prints
`WARNING: MemorySanitizer: use-of-uninitialized-value` at the `if`, followed by "Uninitialized value
was created by a heap allocation" with the stack of the `new`. ASan and UBSan do not report this
program.

- **Clang only.** GCC has no `-fsanitize=memory`. Supported on Linux, FreeBSD and NetBSD.
- **Everything must be instrumented**, including the C++ standard library; otherwise values written
  by uninstrumented code look uninitialised and the reports are false. The run-time intercepts the
  common libc functions, so C code and header-only C++ often work, as the example does. For real C++
  programs build libc++ with `-DLLVM_USE_SANITIZER=MemoryWithOrigins` and compile against it with
  `-stdlib=libc++` (sanitizer wiki, "MemorySanitizerLibcxxHowTo"), and build every dependency the
  same way. That cost is why MSan is the least used of the sanitizers and why Memcheck, which needs
  no recompilation, remains the practical tool for uninitialised reads in many code bases.
- Origin tracking: `-fsanitize-memory-track-origins` (same as `=2`) records the allocation and every
  intermediate store; `=1` records the allocation only and is somewhat faster.
- Use after destruction is checked: after a destructor runs the object's memory is poisoned
  (`-fno-sanitize-memory-use-after-dtor` or `MSAN_OPTIONS=poison_in_dtor=0` turns it off).
- Not combinable with ASan or TSan.
- The C++26 draft changes the language rule (an uninitialised read of an automatic variable becomes
  "erroneous behaviour" with an implementation-chosen value instead of undefined behaviour) but not
  the bug: the program still computes with a value nobody chose. `-ftrivial-auto-var-init=pattern`
  in GCC and Clang makes such reads deterministic for debugging without MSan.

## 5. HWASan and Arm MTE

Both replace redzones and quarantine by a **tag**: a small random number stored in the unused top
bits of the pointer and, separately, for the memory the pointer may access. An access with a
mismatching tag traps.

- **HWASan** (`-fsanitize=hwaddress`) keeps the memory tags in software shadow memory and uses
  AArch64 top-byte-ignore for the pointer tag. Detection is probabilistic: with an 8-bit tag a bad
  access is missed when the tags happen to be equal, about 0.39% of the time by the design
  document's figure. It needs no quarantine, so it finds uses after free long after the free, and
  its memory overhead is a fraction of ASan's. Clang's design document says the AArch64 form is the
  complete one; on x86-64 it uses page aliasing, tags the heap only and is "really only safe for
  applications that do not fork". GCC 16.2's manual says "only available on AArch64" in the
  `-fsanitize=hwaddress` entry and lists x86-64 with `-mlam=u48` or `-mlam=u57` (Intel LAM) in
  another. Measured on Compiler Explorer (x86-64, 2026-11-30): GCC 16.2 compiles and links
  `-fsanitize=hwaddress` for x86-64, warns that `-mlam=u48` "is not compatible" and overrides it to
  `-mlam=u57`, and the program then stops with "FATAL: HWAddressSanitizer requires a kernel with
  tagged address ABI" (exit status 99) on that machine. So the x86-64 form needs a CPU and kernel
  with LAM enabled; it was not seen running. Like ASan it is a testing tool.
- **MTE** (Armv8.5 Memory Tagging Extension) does the same in hardware: a 4-bit tag per 16-byte
  granule of memory, a 4-bit tag in the pointer. The Linux kernel documents the user-space
  interface: memory mapped with `PROT_MTE`, and a per-thread mode set with
  `prctl(PR_SET_TAGGED_ADDR_CTRL, ...)`: synchronous (`PR_MTE_TCF_SYNC`: `SIGSEGV` with
  `SEGV_MTESERR` at the faulting access) or asynchronous (`PR_MTE_TCF_ASYNC`: reported later with
  `SEGV_MTEAERR` and no fault address, cheaper). A 4-bit tag misses one bad access in 16 on average.
  Compiler support: Clang's `-fsanitize=memtag` (its page describes it as under development and
  targeting AArch64 Android), GCC 16's `-fsanitize=memtag-stack` for stack variables on AArch64.
  Heap tagging is done by the allocator (LLVM's page names Scudo). Whether the production fleet has MTE hardware decides if this is available at all:
  check `HWCAP2_MTE`, do not assume.

## 6. GWP-ASan: sampling in production

GWP-ASan is an allocator feature, not a compiler instrumentation. A small fraction of allocations is
placed alone on a page between two inaccessible guard pages; an overflow or underflow of such a
block, or a use after it was freed (the page is made inaccessible), faults, and the handler prints
the allocation and deallocation stacks it recorded. It finds a subset of what ASan finds and only
with some probability per occurrence, in exchange for an overhead low enough to leave on.

- There is **no `-fsanitize=gwp-asan`**. It comes with the allocator: LLVM's Scudo
  (`-fsanitize=scudo`), which the Scudo page says serves allocations on Fuchsia and current Android, TCMalloc
  (`tcmalloc::MallocExtension::ActivateGuardedSampling()`), Chromium's allocator.
- LLVM's implementation: defaults `SampleRate=5000` (one allocation in 5000) and
  `MaxSimultaneousAllocations=16`; options through `GWP_ASAN_OPTIONS`, `__gwp_asan_default_options()`
  or, in Scudo, `SCUDO_OPTIONS=GWP_ASAN_SampleRate=...`.
- TCMalloc's documentation: only allocations of 8 KiB or less are guarded; the sampling rate is in
  bytes allocated.
- A guarded allocation costs a page fault path and at least one page, so on a latency-critical
  thread the sampled allocation is an outlier. That argues again for not allocating there at all,
  not for turning the sampling off elsewhere.
- Use after free detection is transient: guarded slots are reused.

## 7. Microsoft toolchain

- **`/fsanitize=address`** (Visual Studio 2019 16.9 and later, x86 and x64). Compatible with all
  optimisation levels; not with `/RTC`, incremental linking, or Edit and Continue; Microsoft's known
  issues page also lists OpenMP and special case list files as unsupported. Options go in
  `ASAN_OPTIONS` or `__asan_default_options()`. `ASAN_SAVE_DUMPS=name.dmp` writes a dump with the
  report's metadata that Visual Studio opens. `continue_on_error` is a Microsoft addition that
  collects several reports in one run. MSVC has no UBSan, TSan, MSan or LSan.
- **`/RTC1`** (`/RTCs` stack frame checks, `/RTCu` use of uninitialised locals; `/RTCc` reports
  narrowing assignments). Debug builds only: it cannot be combined with optimisation.
- **Debug iterators.** `_ITERATOR_DEBUG_LEVEL` is 2 in debug builds (invalidated and out-of-range
  iterators are reported) and 0 in release builds; level 2 is rejected in a release build.
- **Page heap and Application Verifier** place each heap block against an inaccessible page
  (`gflags` from the Debugging Tools for Windows, per executable): the Windows counterpart of
  running under a guard-page allocator, for binaries that cannot be rebuilt.

## 8. Valgrind Memcheck and when to prefer it

Memcheck runs the unmodified binary on a synthetic CPU and tracks, for every bit, whether it is
defined and, for every byte, whether it is addressable.

| | Memcheck | ASan (+ MSan) |
|---|---|---|
| Rebuild needed | no (`-g` helps) | yes, the whole program |
| Uninitialised reads | yes, bit-precise, reported when used in a branch, address or system call | MSan only, with everything instrumented |
| Heap errors | yes | yes |
| Stack and global overflows | no | yes |
| Threads | serialised: one thread runs at a time | run in parallel |
| Cost | 20 to 30 times slower by its quick-start guide | 2x by Clang's documentation |

```bash
# not executed here; options from the Valgrind 3.28 manual
valgrind --leak-check=full --show-leak-kinds=definite,indirect --track-origins=yes \
         --error-exitcode=99 ./app args
valgrind --vgdb=yes --vgdb-error=0 ./app     # then, in gdb: target remote | vgdb
```

- `--track-origins=yes` says where an uninitialised value was created; the manual says it halves
  Memcheck's speed.
- `--vgdb-error=0` stops before the first instruction and waits for GDB; with a number N it stops at
  the N-th error. Inside GDB, `monitor leak_check` runs a leak search on demand.
- The manual recommends `-O0` or `-O1`; at `-O2` and above Memcheck can report uninitialised-value
  errors that are artefacts of optimisation.
- Use it when the binary or one of its libraries cannot be rebuilt, when the defect is an
  uninitialised read and MSan's whole-program requirement cannot be met, or on an architecture a
  sanitizer does not support. Use ASan otherwise: it sees the stack and globals and is fast enough to
  run the whole test suite.
- A program built with a sanitizer is not run under Valgrind; choose one.

glibc has lighter checks that need no rebuild: preloading `libc_malloc_debug` and setting
`MALLOC_CHECK_` (or the tunable `glibc.malloc.check`) makes `malloc` tolerate and report simple
errors such as a double free or a one-byte overrun; `MALLOC_PERTURB_` (tunable
`glibc.malloc.perturb`) fills allocated and freed memory with a byte pattern so that reads of
uninitialised or freed memory stop returning zeros. They find far less than ASan.

## 9. On a low-latency code base

- Run the unit, integration and replay tests under ASan plus UBSan on every change, and under TSan
  as a second configuration. Feed-replay tests are valuable here: they drive the hot path with real
  message sequences while the sanitizer watches.
- Pools, arenas and ring buffers are where sanitizers go blind. Poison what is not handed out, or
  give the allocator a debug mode that forwards each request to `operator new`, and run the
  sanitizer configuration in that mode.
- Pre-faulted, locked, huge-page memory and thread pinning are start-up code; under a sanitizer
  `mlockall` may fail or lock the shadow too. Make that code tolerate failure in the sanitizer
  configuration instead of disabling the tests.
- Never draw a performance conclusion from a sanitizer build, and never ship one: the run-times are
  documented as not designed for production use.
- What can stay on in production: hardened standard-library modes
  (`sanitizers-ub-threads-realtime.md` section 6), trap-mode UBSan checks if their cost was measured,
  GWP-ASan in the allocator of the non-critical threads, MTE where the hardware has it.

## Sources

- Clang 23.1: AddressSanitizer, LeakSanitizer, MemorySanitizer, Hardware-assisted AddressSanitizer
  Design Documentation, Sanitizer special case list; https://releases.llvm.org/23.1.0/tools/clang/docs/
- LLVM 23.1: GWP-ASan, MemTagSanitizer, Scudo Hardened Allocator; https://releases.llvm.org/23.1.0/docs/
- LLVM sources, `compiler-rt/lib/asan/asan_flags.inc`, `sanitizer_common/sanitizer_flags.inc`,
  `lsan/lsan_flags.inc`, `gwp_asan/options.inc` (main branch, 2026-11-27).
- Sanitizer wiki (github.com/google/sanitizers/wiki): AddressSanitizerAlgorithm,
  AddressSanitizerUseAfterReturn, AddressSanitizerContainerOverflow,
  AddressSanitizerInitializationOrderFiasco, AddressSanitizerOneDefinitionRuleViolation,
  AddressSanitizerLeakSanitizer, AddressSanitizerAndDebugger, MemorySanitizerLibcxxHowTo.
- GCC 16.2 manual, "Program Instrumentation Options" and "Warning Options" (`-Wodr`);
  libstdc++ manual, "Macros" (`_GLIBCXX_SANITIZE_VECTOR`).
- Linux kernel documentation, "Memory Tagging Extension (MTE) in AArch64 Linux".
- TCMalloc, `docs/gwp-asan.md`.
- Microsoft Learn: "AddressSanitizer", "/fsanitize", "AddressSanitizer runtime", "AddressSanitizer
  known issues", "Error: container-overflow", "/RTC (Run-time error checks)", "_ITERATOR_DEBUG_LEVEL", "GFlags and PageHeap".
- Valgrind 3.28: Quick Start, FAQ, Memcheck manual, "Using and understanding the Valgrind core:
  Advanced Topics" (gdbserver); https://valgrind.org/docs/manual/
- glibc manual: "Heap Consistency Checking", "Memory Allocation Tunables".
