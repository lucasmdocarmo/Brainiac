# Method and triage: from a symptom to a proven cause

A procedure for any defect, a checklist per class of symptom, and the cases that need their own
approach: memory corruption and lifetime bugs, "only fails in the optimised build", one-definition-rule
violations, initialisation order, ABI mismatches and suspected compiler bugs. Tools are described in
the other reference files; this one says which to use when and what counts as proof. Checked on
2026-11-27 (sources at the end). The programs were compiled and run on GCC 16.2, Clang 23.1 and,
where portable, MSVC 19.51, with the results stated next to them.

## 1. The method

Five steps. The discipline is to finish each before starting the next, and to write down what was
observed, not what was concluded.

### Reproduce

- Get the failure to happen on demand, or measure how often it happens (failures per N runs). A
  rate is a reproduction: it tells you whether a change mattered.
- Capture the exact inputs: the build (build ID, compiler, flags), the configuration, the input
  data, the machine, the load. For a service, a recording of the input stream replayed into the
  component is worth more than any description.
- Keep the evidence of the original failure: the core, the logs, the sanitizer report. Do not
  overwrite it while experimenting.
- If it cannot be reproduced, do not guess a fix. Add the instrumentation that will explain the
  next occurrence (a core, a flight recorder, an assertion on the suspected invariant) and wait.

### Minimise

- Shrink the input (delta debugging: remove half, keep the half that still fails), then the
  configuration, then the code path. A fuzzer's `-minimize_crash=1` or `afl-tmin` does this for
  inputs (`fuzzing.md`); `cvise` does it for source files (section 4).
- Stop minimising when the failure is fast and reliable, not when it is pretty.
- The reduced case becomes the regression test.

### Bisect

Find the boundary between working and failing along some axis, by halving:

| Axis | How |
|---|---|
| history | `git bisect` with a script that exits 0 for good, 1 for bad, 125 for "cannot test"; the user runs git, and the script must build and test unattended |
| input | the minimised case above |
| build flags | same source, switch one flag at a time between the working and the failing configuration |
| translation units | compile half of the files with the working flags, half with the failing ones |
| time | under `rr`, the event number: `when`, then run to the midpoint and check the invariant |
| data | a watchpoint on the corrupted location and `reverse-continue` is a bisection in one step |
| dependencies | swap one library version at a time |

Bisection needs a test that gives the same answer every time. For an intermittent failure, run the
test enough times per step that a "good" verdict is believable, or bisect on a deterministic
symptom of the same bug (a sanitizer report instead of the crash).

### Hypothesise

- State one cause that explains **all** observations, including the ones that seem unrelated
  ("only after reconnect", "only with more than 64 instruments"). An explanation that covers four
  of five facts is wrong or incomplete.
- Say what the hypothesis predicts that has not been observed yet. That prediction is the test.
- Prefer hypotheses about your own code. The compiler, the kernel and the standard library are
  wrong far less often than code that was changed last week (section 4 gives the procedure for the
  rare real case).

### Verify

- Run the experiment that would **disprove** the hypothesis. "The crash went away after my change"
  is not verification if the crash was intermittent or the change moved memory layout.
- Explain the mechanism from cause to symptom in a few sentences, with addresses or values from the
  evidence. If a step is "somehow", the investigation is not finished.
- Fix, then show the reproduction no longer fails **and** fails again when the fix is reverted.
- Add the regression test; run it under the sanitizer that would have caught the defect.
- Look for the same defect elsewhere: the pattern, not only the instance.

## 2. Checklists by symptom

### Crash with a signal

- [ ] Signal and `si_addr`: null-plus-offset, wild address, stack guard page (overflow), or trap
      (`core-dumps-and-debug-info.md` section 3)
- [ ] Stacks of **all** threads; is the crashing thread the culprit or the victim?
- [ ] Binary, libraries and debug information match the core (build IDs)
- [ ] The object being accessed: valid? already destroyed? owned by another thread?
- [ ] Reproduce under ASan and UBSan; then under `rr` with a watchpoint if the corruption is remote
- [ ] If the stack is nonsense: stack overflow (deep recursion, a large local array or `alloca`) or
      a smashed return address; look at raw stack words

### `abort`, `std::terminate`, assertion

- [ ] The message, if any (`assert`, a hardened-library check, glibc "malloc(): corrupted ...",
      "double free or corruption", "pure virtual method called", "terminate called after throwing
      an instance of ...")
- [ ] Frames just above `abort`: which mechanism called it
- [ ] For an uncaught exception: `catch throw` in the debugger and run again to get the throwing
      stack; check for `noexcept` functions and destructors on the path
- [ ] For a glibc heap message: the heap was corrupted **earlier**; go to section 3

### Hang or no progress

`concurrency-debugging.md` section 2.

### Wrong result, deterministic

- [ ] Smallest input that shows it; expected value computed independently
- [ ] Bisect by history or by data flow: where does the value first differ from the expected one?
      (`rr` and `reverse-continue` on the wrong variable)
- [ ] Integer conversions, signed and unsigned mixing, overflow, floating-point comparison,
      uninitialised members (MSan or Memcheck), order of evaluation
- [ ] Same result at `-O0` and `-O2`? If not, section 4

### Works in debug, fails in release (or the reverse)

Section 4. The short version: it is undefined behaviour or a race until proven otherwise.

### Fails only in production

- [ ] What differs: data volume, uptime, thread count, core count, kernel, CPU model, memory
      pressure, library versions, time zone and clock, network errors, start-up order
- [ ] Is a core produced and kept there? Is the build ID logged? (`core-dumps-and-debug-info.md`)
- [ ] Can production input be captured and replayed against the same binary elsewhere?
- [ ] What can be left on in production at acceptable cost: hardened library checks, GWP-ASan, a
      flight recorder (`sanitizers-memory.md` section 9)

### Crash before `main` or after it returns

- [ ] `starti`, then breakpoints: the failure is in a static initialiser or a library constructor
- [ ] Initialisation order across translation units (section 6)
- [ ] After `main`: static destructors run in reverse order of construction; a thread still
      running while globals are destroyed; a function-local static used from a destructor of
      another static
- [ ] `exit` called from a thread while others still run

### Memory grows

Not a crash, and mostly not this skill:
`.claude/skills/cpp-memory-allocators/references/review-checklist.md` separates a leak (LSan,
`sanitizers-memory.md` section 3) from retention and fragmentation.

## 3. Memory corruption and lifetime bugs

The defining property: the place that crashes is not the place that is wrong. A stray write damages
an object that is used much later by unrelated code. Reading the crash site harder does not help.
Find the write.

Order of attack:

1. **AddressSanitizer on the reproduction.** If the corrupting access is out of bounds or uses
   freed memory, the report names the access, the object, its allocation and its free. Most
   corruptions end here.
2. **If ASan is silent**, the write was through a valid pointer to the wrong live object (a stale
   index, a type confusion, a race, an overflow that jumps the redzone), or it happens in
   uninstrumented code, or inside a custom allocator's block. Then:
   - under `rr`: run to the crash, `watch -l` the damaged location, `reverse-continue`
     (`gdb-and-rr.md` section 8);
   - without `rr`: a hardware watchpoint from the moment the object is created, if the object and
     moment can be identified; or make the allocator of that object page-granular with a guard
     page so the stray write faults;
   - TSan, if two threads are involved.
3. **If it cannot be reproduced**, read the core for patterns: which bytes are wrong, and what
   they look like. ASCII text in a pointer field points at a string overflow from the neighbouring
   object; a small integer in a pointer field at a type confusion or a stale union member; a
   repeated fill byte at a debug allocator's freed or uninitialised pattern; one flipped bit at
   hardware (check the machine's corrected-error counters before blaming code). Then identify the
   neighbour in memory: heap blocks adjacent to the damaged one, the previous local in the frame.

Lifetime bugs in modern C++ are mostly not `delete` twice. They are references and views that
outlive what they refer to:

| Pattern | Example | What catches it |
|---|---|---|
| view of a temporary | `std::string_view v = make_string();` | Clang `-Wdangling`, `-Wdangling-gsl`; ASan `stack-use-after-scope` at run time |
| reference to an element across a reallocation | `auto& first = v.front(); v.push_back(x); use(first);` | ASan `heap-use-after-free`; `_GLIBCXX_DEBUG` for iterators |
| reference returned to a local or a temporary argument | `const T& min(const T&, const T&)` bound to temporaries | GCC `-Wdangling-reference`, `-Wdangling-pointer`; ASan |
| lambda capturing by reference stored beyond the scope | `[&] { ... }` posted to another thread or kept in a callback list | ASan `stack-use-after-return`/`-scope`; TSan if concurrent |
| `this` captured by a callback that outlives the object | timer or I/O handler fires after destruction | ASan; ownership design (cancel in the destructor, or shared ownership) |
| range-for over a temporary's member (before C++23) | `for (auto& x : make().items())` | ASan; C++23 extends the temporaries' lifetime in the range initialiser |
| coroutine parameter by reference used after the first suspension | | ASan |
| object used after `std::move` | not undefined for standard types, but a logic error | clang-tidy `bugprone-use-after-move` |
| iterator or pointer into a container modified by another thread | | TSan, then ASan |

Compiler warnings come first because they cost nothing: build with the repo's warning set and read
`-Wdangling*`, `-Wreturn-local-addr`/`-Wreturn-stack-address`, `-Wuse-after-free` (GCC, level 2 is
in `-Wall`) and `-Wmismatched-new-delete` before running anything.

## 4. "Only fails in the optimised build"

The optimiser assumes the program has no undefined behaviour and uses that assumption to delete and
reorder code. A program with undefined behaviour therefore changes meaning between optimisation
levels, compilers and versions. Such a failure is a bug in the program in nearly every case; the
procedure below finds which kind, and only at its end considers the compiler.

<!-- test: gcc | -O0 | args alias | expect /result=0/ | exit 0 -->
<!-- test: gcc | -O2 | args alias | expect /result=1/ | exit 0 -->
<!-- test: gcc | -O2 -fno-strict-aliasing | args alias | expect /result=0/ | exit 0 -->
<!-- test: clang | -O0 | args alias | expect /result=0/ | exit 0 -->
<!-- test: clang | -O2 | args alias | expect /result=1/ | exit 0 -->
<!-- test: clang | -O2 -fno-strict-aliasing | args alias | expect /result=0/ | exit 0 -->
<!-- test: clang | -O1 -g -fsanitize=type | args alias | expect /TypeSanitizer: type-aliasing-violation/ -->
<!-- test: gcc | -O2 -g -fsanitize=address,undefined | args alias | expect /result=1/ | exit 0 -->
```cpp
// C++20
// With the argument "alias" both pointers refer to the same int: undefined behaviour, because an
// int is written through a float lvalue. The result then depends on the optimisation level.
#include <cstdio>
#include <string_view>

#if defined(_MSC_VER) && !defined(__clang__)
#  define NOINLINE __declspec(noinline)
#else
#  define NOINLINE [[gnu::noinline]]
#endif

// The compiler may assume an int* and a float* never point at the same object.
NOINLINE int reset_and_count(int* count, float* ratio) {
    *count = 1;
    *ratio = 0.0F;
    return *count;  // with strict aliasing the compiler returns the constant 1
}

int main(int argc, char** argv) {
    int count = 0;
    float ratio = 1.0F;
    const bool alias = argc > 1 && std::string_view(argv[1]) == "alias";
    const int result = alias ? reset_and_count(&count, reinterpret_cast<float*>(&count))
                             : reset_and_count(&count, &ratio);
    std::printf("result=%d\n", result);
    return 0;
}
```

Measured with the argument `alias`, on GCC 16.2 and Clang 23.1 alike:

| Flags | Output |
|---|---|
| `-O0` | `result=0` |
| `-O2` | `result=1` |
| `-O2 -fno-strict-aliasing` | `result=0` |
| `-O2 -fsanitize=address,undefined` (GCC) | `result=1`, **no report** |
| `-O1 -fsanitize=type` (Clang) | `TypeSanitizer: type-aliasing-violation`: "WRITE of size 4 ... with type float accesses an existing object of type int" |

Neither compiler warned with `-Wall -Wextra`. ASan and UBSan have no check for this rule: the
flag experiment and TypeSanitizer are what find it.

### Procedure

1. **Sanitizers first**, on the failing optimisation level: ASan with UBSan, then TSan, then MSan
   or Memcheck for uninitialised reads. A report here ends the search.
2. **Flags as diagnostics.** Rebuild the failing configuration with one flag at a time. If the
   failure disappears, the flag names the rule the code breaks. GCC's own bug-reporting page tells
   reporters to do exactly this before filing ("if compiling with `-fno-strict-aliasing -fwrapv
   -fno-aggressive-loop-optimizations` makes a difference ... then your code is probably not
   correct").

   | Flag (GCC and Clang unless noted) | If the failure disappears, look for |
   |---|---|
   | `-fno-strict-aliasing` | access through a pointer or reference of an unrelated type: `reinterpret_cast`, unions read through another member, casts of buffers to structs |
   | `-fwrapv` | signed integer overflow: loop counters, hash computations, `a + b < a` checks |
   | `-fno-delete-null-pointer-checks` | a pointer dereferenced before it is null-checked, or a member function called through null |
   | `-fno-aggressive-loop-optimizations` (GCC) | a loop that overflows a signed counter or indexes past an array bound |
   | `-fno-lifetime-dse` (GCC) | reliance on memory contents written before a constructor ran or read after a destructor, for example in a custom `operator new` that pre-fills objects |
   | `-ftrivial-auto-var-init=zero` or `=pattern` | an uninitialised automatic variable |
   | `-fno-inline`, `-fno-optimize-sibling-calls` | usually a lifetime or stack-layout dependence, not inlining itself |
   | `-ffp-contract=off`, no `-ffast-math` | floating-point results that depend on fused multiply-add or reassociation; not undefined behaviour, but a real difference between builds |

   These flags are instruments. Leaving one on to make the symptom go away keeps the defect and
   costs performance on every hot loop; the fix is in the code. A code base that deliberately
   relies on one (some do, with `-fno-strict-aliasing`) records it as a build decision
   (`.claude/skills/cpp-compilers-codegen/SKILL.md`).
3. **Bisect by translation unit.** Compile half of the files at the working level and half at the
   failing one, link, test, and halve again until one file remains.
4. **Bisect by function** inside that file: GCC `#pragma GCC optimize ("O0")` or
   `__attribute__((optimize("O0")))` (the manual says the attribute "should be used for debugging
   purposes only"); Clang `[[clang::optnone]]` or `#pragma clang optimize off` / `on`.
5. **Read the difference.** Diff the assembly of the one function at both levels
   (`.claude/skills/cpp-compilers-codegen/references/reading-compiler-output.md`). A check that
   vanished, a load that was hoisted out of a loop, or a store that was dropped points at the
   assumption the code violates.
6. **Only now suspect the compiler**, and then prove it: a self-contained source file, with no
   undefined behaviour (clean under the sanitizers and at `-O0`), that produces a wrong result at
   a stated version and flags.
   - Bisect optimisation passes. Clang: `-mllvm -opt-bisect-limit=N` runs only the first N
     skippable passes (`-opt-bisect-limit=-1` prints the numbered list); halve N. GCC:
     `-fdisable-tree-<pass>`, `-fdisable-rtl-<pass>`, and the per-optimisation `-fno-...` flags
     listed by `-Q --help=optimizers`.
   - Reduce the source with `cvise` (version 2.12.0; a parallel Python reimplementation of
     C-Reduce) or `creduce`: both take an "interestingness test", a script that exits 0 when the
     file still shows the problem, and delete code until nothing more can be removed. The script
     must also reject programs with undefined behaviour (compile with warnings as errors and run
     under the sanitizers inside it), or the reducer will happily produce a reduced file that
     "fails" because it is invalid. `llvm-reduce` does the same on LLVM IR.
   - Try the newest release of the compiler and the other compiler. Search the bug tracker.
   - Report with what the project asks for. GCC: version, exact command line, and the
     preprocessed file from `-save-temps` (or use `-freport-bug`). LLVM: "How to submit an LLVM
     bug report".
   - Work around it narrowly (one function, one pass), with a comment that links the bug report
     and names the compiler versions, and a test that will tell when it can be removed.

## 5. One-definition-rule violations

Two translation units define the same class, inline function or template differently: different
members, different macros in effect (`NDEBUG`, a feature macro, `_GLIBCXX_DEBUG`), different
packing, different compiler flags that change layout. The linker keeps one definition of each
inline function and discards the others without comparing them. No diagnostic is required and the
behaviour is undefined: typically one half of the program reads an object with the other half's
layout.

<!-- file: pricing.cpp -->
```cpp
// C++20  (second translation unit: pricing.cpp)
// Its own idea of Tick: same name, different member types.
struct Tick {
    long price;
    long quantity;
};

int total(const Tick& tick) { return static_cast<int>(tick.price + tick.quantity); }
```

<!-- only: none -->
<!-- test: gcc | -O2 | exit 0 -->
<!-- test: gcc | -O2 -flto | exit 0 -->
<!-- test: gcc | -O1 -g -fsanitize=address | expect /stack-buffer-overflow/ | exit nonzero -->
```cpp
// C++20  (first translation unit)
#include <cstdio>

struct Tick {
    int price;
    int quantity;
};

int total(const Tick& tick);  // defined in pricing.cpp, which was compiled with a different Tick

int main() {
    const Tick tick{100, 5};
    std::printf("total=%d\n", total(tick));  // expected 105
    return 0;
}
```

Measured on Compiler Explorer, building both files in one command:

- GCC 16.2 `-O2` and Clang 23.1 `-O2 -flto`: no diagnostic; the program printed a meaningless
  number (for example `total=-1190037004`) and exited with 0.
- GCC 16.2 `-O2 -flto`: at link time, `warning: type 'struct Tick' violates the C++ One Definition
  Rule [-Wodr]`, with notes naming both definitions and "the first difference of corresponding
  definitions is field 'price'". The program still links and still prints garbage.
- GCC 16.2 `-fsanitize=address`: `stack-buffer-overflow` in `total`, reading past the 8-byte
  object. ASan catches the consequence here because the sizes differ; with equal sizes and
  different meaning it would not.

How to find them:

| Tool | Finds | Needs |
|---|---|---|
| GCC `-Wodr` (on by default) and `-Wlto-type-mismatch` | differing type and declaration definitions | an LTO link (`-flto`); worth a CI job even if releases are not built with LTO |
| ASan `detect_odr_violation` | the same global **variable** defined in two modules | an executable plus shared libraries, ASan build |
| the symptoms | an object whose members are "shifted", a `sizeof` that differs between two files (print it from both), a crash that disappears when a header's include order changes | suspicion |
| build hygiene | | every translation unit of a program compiled with the same language standard, the same library configuration macros and the same layout-affecting flags |

Typical sources: a header whose content depends on a macro that only some files define; two
unrelated classes with the same name in the global namespace in different files (put file-local
types in an unnamed namespace); a static library built with different flags than its user; an
`inline` function that reads a macro.

## 6. Order of static initialisation and destruction

Objects with static storage duration in **one** translation unit are initialised in order of
definition. Across translation units the order of dynamic initialisation is unspecified. Code that
runs before `main` and reads another file's global may see it unconstructed.

- Detect: ASan with `check_initialization_order=1`, and `strict_init_order=1` for the latent cases
  (`sanitizers-memory.md` section 2.6, with a two-file program that crashes on libstdc++ and
  silently misbehaves on libc++).
- Locate: `gdb`, `starti`, breakpoint on the constructor in question, `bt`.
- Inventory: Clang's `-Wglobal-constructors` lists every global that needs a dynamic initialiser
  and `-Wexit-time-destructors` every one that needs a destructor at exit. On a latency-critical
  program the list should be short and reviewed.
- Fix: `constexpr` or `constinit` (C++20) data that needs no run-time initialisation; a
  function-local static for lazy construction (its initialisation is thread-safe since C++11, and
  costs a guard check on each call, so keep the call off the hot path by caching the reference at
  start-up); or explicit initialisation from `main` in a stated order.
- Destruction is the mirror image and bites at shutdown: a detached or still-running thread uses a
  global that has been destroyed; a logger destroyed before the last object that logs in its
  destructor. Join threads before `main` returns, and decide deliberately which singletons are
  never destroyed.

## 7. ABI mismatches

Two pieces of code that disagree about how something is represented or passed, linked into one
program. The compiler sees each side alone, so nothing is diagnosed; the failure is a crash or
garbage at the boundary.

| Mismatch | How it shows | How to confirm |
|---|---|---|
| libstdc++ dual ABI: `_GLIBCXX_USE_CXX11_ABI` 0 on one side, 1 on the other | link errors mentioning `std::__cxx11` or `[abi:cxx11]` (the libstdc++ manual describes this as the usual sign); when hidden behind a C interface, crashes in `std::string` or `std::list` code | `nm -C lib.a \| grep __cxx11`; the macro in both builds' command lines |
| `_GLIBCXX_DEBUG` or MSVC `_ITERATOR_DEBUG_LEVEL` differs | containers passed across the boundary have different sizes | `sizeof(std::vector<int>)` printed from both sides |
| different standard libraries (libstdc++ and libc++) across a C++ interface | link errors if you are lucky (`std::__1::` versus `std::`); crashes if types cross through `void*` | `ldd` on a trusted binary, or `readelf -d` for `NEEDED` |
| struct layout: `#pragma pack`, `-fpack-struct`, `-fshort-enums`, alignment attributes, a member added without recompiling users | fields read at the wrong offset | `ptype /o` in GDB on both sides; `static_assert(sizeof(T) == N)` in the header |
| calling convention changes with target flags | GCC's `-Wpsabi` note at compile time when a vector type is passed without the matching `-m` flag | compile both sides with the same `-march`/`-m` options |
| exceptions or RTTI across a boundary built with `-fno-exceptions` or `-fno-rtti` | `terminate` when an exception reaches the foreign frames; `dynamic_cast` failures | flags of both builds |
| a header and a prebuilt library from different versions | anything | the build ID and version of what was actually loaded: `info sharedlibrary` in GDB, `/proc/<pid>/maps` |
| Windows: mixing `/MT` and `/MD`, or debug and release run-times | memory allocated by one run-time freed by another: heap corruption | the modules' imports; one run-time per process |

Rules that prevent the class: one toolchain, one standard library and one set of ABI-affecting
flags per program, enforced by the build (a toolchain file, not per-target flags); C-compatible or
versioned types at boundaries between separately built components; `static_assert` on the size and
key offsets of structs that cross a boundary or go on the wire.

## 8. What counts as done

| Claim | Evidence |
|---|---|
| "this is the cause" | the mechanism explained step by step with values from the core, the recording or the report; a prediction made from it and confirmed |
| "it is fixed" | the reproduction fails before the change and passes after, a meaningful number of times for an intermittent failure; reverting the change brings the failure back |
| "it stays fixed" | a regression test in the suite, running under the sanitizer that detects this class |
| "it is not elsewhere" | a search for the pattern (a grep, a clang-tidy check, a compiler warning turned on) with its result |
| "performance did not regress" | the latency distribution of the hot path before and after, from the release build, when the fix touched it |

## Sources

- GCC 16.2 manual: "Options That Control Optimization" (`-fstrict-aliasing`,
  `-fdelete-null-pointer-checks`, `-faggressive-loop-optimizations`, `-flifetime-dse`), "Options for
  Code Generation Conventions" (`-fwrapv`, `-ftrapv`), "Warning Options" (`-Wodr`,
  `-Wlto-type-mismatch`, `-Wpsabi`, `-Wuse-after-free`), "C++ Dialect Options"
  (`-Wdangling-reference`), "Common Function Attributes" (`optimize`), "Function Specific Option
  Pragmas", "GCC Developer Options" (`-fdisable-*`, `-freport-bug`); "Reporting Bugs",
  https://gcc.gnu.org/bugs/
- Clang 23.1: Attribute reference (`optnone`), Diagnostics reference (`-Wglobal-constructors`,
  `-Wexit-time-destructors`, `-Wdangling`), TypeSanitizer; LLVM 23.1: "Using -opt-bisect-limit to
  debug optimization errors", `llvm-reduce`, "How to submit an LLVM bug report".
- C-Vise (github.com/marxin/cvise, v2.12.0) and C-Reduce (github.com/csmith-project/creduce) READMEs.
- libstdc++ manual: "Dual ABI".
- cppreference: "Undefined behavior", "Static initialization order fiasco", "Definitions and ODR",
  range-based `for` (C++23 lifetime extension), `constinit`.
- Sanitizer wiki: AddressSanitizerInitializationOrderFiasco,
  AddressSanitizerOneDefinitionRuleViolation.
