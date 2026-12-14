# Reading what the compiler produced

How to look at the result of a compilation at each level (assembly, the compiler's intermediate
representations, optimisation remarks, a throughput model), how the pass pipelines are organised, and
how undefined behaviour changes the result. Checked on 2026-11-26 against the GCC 16.2 manual, the
LLVM 23.1 documentation (opt, llvm-mca, llvm-objdump, Remarks, New Pass Manager, OptBisect), the GNU
binutils 2.47 manual and Microsoft Learn. The command lines in sections 1, 3 and 4 that name GCC or
Clang options were run on Compiler Explorer with GCC 16.2 and Clang 23.1, and the outputs quoted are
from those runs; `objdump`, `opt`, `llc` and `opt-viewer` invocations were not executed.

## 1. Assembly

| Goal | Command |
|---|---|
| assembly from the compiler, Intel syntax | `g++ -O2 -S -masm=intel -o - x.cpp`; `clang++ -O2 -S -masm=intel -o - x.cpp` |
| the same with the compiler's own comments (options in effect, source lines, variable names) | add `-fverbose-asm` (GCC, Clang) |
| MSVC listing | `cl /O2 /c /FA x.cpp` writes `x.asm`; `/FAs` adds source lines, `/FAc` machine code |
| disassemble a built binary | `objdump -d -C -M intel --no-show-raw-insn app` (binutils); `llvm-objdump -d -C --x86-asm-syntax=intel --no-show-raw-insn app` |
| one function only | `objdump -d -C --disassemble=<mangled symbol> app`; `llvm-objdump -d --disassemble-symbols=<symbol> app` |
| with source interleaved (needs `-g`) | `objdump -d -S -l app`; `llvm-objdump -d -S app` |
| branch targets drawn as arrows | `objdump -d --visualize-jumps app` |
| on Windows | `dumpbin /DISASM app.exe` |

The assembly that `-S` prints is what the compiler emitted for one translation unit **before**
linking: LTO, identical-code folding, BOLT and PLT stubs are not in it. For the code that runs,
disassemble the final binary, or look at the samples in `perf annotate`.

### Compiler Explorer (godbolt.org) as a workflow

- One pane per compiler and flag set, side by side; the diff view compares two outputs. Pin the
  exact compiler versions the project uses, with the project's real flags (`-O2`, `-march=`, the
  standard): the default of a pane is no optimisation.
- Colours link source lines to instructions; the filters hide directives, comments and library
  functions.
- Tools that can be attached to a pane, as offered on 2026-11-26: `llvm-mca`, `readelf`, `nm`, `ldd`,
  `strings`, `pahole`, `bloaty`, `llvm-dwarfdump`, `clang-tidy`, `include-what-you-use`, OSACA. Clang
  panes add an optimisation-remark view and a pass-by-pass pipeline view; GCC panes can show the
  GIMPLE and RTL dumps.
- Compilers available there include GCC 16.2, Clang 23.1, MSVC 19.51, Intel ICX 2026.0, `zig c++`
  0.17 and cross compilers for AArch64, RISC-V and others. Programs can be executed (the examples in
  this skill were).
- Make the function under study observable: take inputs as parameters and return the result, or the
  optimiser folds everything to a constant. Do not put secrets or proprietary code into a public
  service; a short link stores the source on the server.

### What to look for in a hot function

- `call` instructions that should have been inlined; a `call` through a register or memory
  (`call rax`, `call [rax+16]`) is a virtual or function-pointer call; `call foo@PLT` is a call into
  a shared library or an interposable symbol.
- Loads and stores to the stack inside a loop (a value that could not be kept in a register, often
  because of possible aliasing).
- A division (`div`, `idiv`) where a shift or a multiplication was expected (a divisor the compiler
  could not see as a constant; a signed type where unsigned was meant).
- Vector registers: `xmm` with packed instructions (`addps`, `paddd`) is 128-bit SIMD; `ymm` 256-bit;
  `zmm` 512-bit. `addss`/`addsd` on `xmm` is scalar code.
- A call to `__cxa_guard_acquire` (a function-local static's initialisation check),
  `__tls_get_addr` (general-dynamic thread-local access), `operator new`, `memcpy` with a variable
  size, `__cxa_throw`: each is a cost that the source hid.
- The hot path as a straight fall-through, with error handling after the `ret` or in a `.cold`
  symbol.

## 2. A throughput model: llvm-mca

`llvm-mca` simulates how a sequence of instructions flows through the out-of-order back end of a
given CPU model, using LLVM's scheduling tables, and reports cycles, micro-operations and port
pressure.

```bash
clang++ -O2 -march=skylake -S -o - kernel.cpp | llvm-mca -mcpu=skylake -iterations=100 \
        -timeline -bottleneck-analysis
```

Mark the region in the source (GCC and Clang):

```cpp
// C++17
int scaled_sum(int a, int b) {
    __asm volatile("# LLVM-MCA-BEGIN scaled_sum" ::: "memory");
    a += 42;
    a *= b;
    __asm volatile("# LLVM-MCA-END" ::: "memory");
    return a;
}
```

The first lines of a report, here for the loop of `add_scaled` from
`references/source-level-codegen.md` on `-mcpu=skylake` (Compiler Explorer, llvm-mca trunk):

```text
Iterations:        100
Instructions:      15300
Total Cycles:      3613
Total uOps:        20500

Dispatch Width:    6
uOps Per Cycle:    5.67
IPC:               4.23
Block RThroughput: 34.2
```

What the manual says the model leaves out, and therefore what its numbers do not mean:

- It "assumes that instructions have all been decoded and placed into a queue": fetch and decode are
  not modelled, front-end bottlenecks are not diagnosed, and **branch prediction is not modelled**.
- Its load/store unit "does not know anything about cache hierarchy" and does not predict cache
  hits or misses; loads get the optimistic L1-hit latency. It assumes loads and stores do not alias.
- The input is repeated as if it were a loop body (`-iterations`), so a straight-line block is
  analysed as a loop-carried dependency chain.

Use it to compare two instruction sequences for a dependency chain or port contention on a named
core. Do not use its cycle count as a latency prediction: confirm with a benchmark and hardware
counters on the target (`.claude/skills/cpp-testing/references/benchmarks.md`). The markers inhibit
optimisation around them (the `"memory"` clobber), so remove them from production code.

## 3. The compiler's own view: remarks and dumps

### Optimisation remarks

| Compiler | Option | What you get |
|---|---|---|
| GCC | `-fopt-info` (same as `-fopt-info-optimized`), `-fopt-info-missed`, `-fopt-info-all`; restrict to a group with `-ipa`, `-loop`, `-inline`, `-omp`, `-vec`: `-fopt-info-vec-missed`, `-fopt-info-inline-optimized`; `=file` to write a file | one line per decision with source position |
| GCC | `-fsave-optimization-record` | a compressed JSON file per source file (`SRCFILE.opt-record.json.gz`) with the same information plus execution counts, machine-readable; the manual calls the option experimental |
| Clang | `-Rpass=<regex>`, `-Rpass-missed=<regex>`, `-Rpass-analysis=<regex>` | diagnostics from passes whose name matches: `inline`, `loop-vectorize`, `slp-vectorizer`, `licm`, `gvn`; `.*` for all |
| Clang | `-fsave-optimization-record` (YAML by default; `=bitstream`), `-foptimization-record-file=`, `-foptimization-record-passes=<regex>` | `x.opt.yaml` next to the object |
| Clang | `-fdiagnostics-show-hotness` with a profile | each remark carries the execution count of the code it concerns, so the list can be sorted by what is hot |
| LLVM tools | `opt-viewer.py`, `opt-stats.py`, `opt-diff.py` in `llvm/tools/opt-viewer` of the LLVM source tree | HTML pages with the remarks placed in the source; statistics; a diff between two builds |
| MSVC | `/Qvec-report:2`, `/Qpar-report:2` | vectoriser and paralleliser messages only |

Inlining remarks as printed for a three-line test (Compiler Explorer): Clang 23.1 with
`-Rpass=inline`: "remark: '_ZL1fi' inlined into '_Z1hi' with (cost=-15025, threshold=337)"; GCC
16.2 with `-fopt-info-inline-all`: "optimized: Inlining int f(int)/1 into int h(int)/2" and "missed:
not inlinable: int h(int)/2 -> int g(int)/3, function body not available". Read the "missed"
remarks for the functions the profile says are hot, not the whole file.

Remarks use debug locations, so they are positioned by line only when debug information is on or the
compiler adds minimal line tables for the purpose; code from macros and inlined templates can be
attributed to a surprising line.

### GCC: GIMPLE and RTL

GCC lowers the C++ front end's trees to **GENERIC**, then to **GIMPLE**: three-address statements,
soon in SSA form, on which the "tree" optimisers work (inlining and the other interprocedural
passes, value-range propagation, loop optimisers, vectoriser). Then it expands to **RTL** (register
transfer language), a low-level form close to machine instructions, on which combine, scheduling,
register allocation (IRA and LRA) and the final peepholes run. LTO streams GIMPLE.

| Dump | Option |
|---|---|
| list of passes and whether each is on | `-fdump-passes` (to standard error) |
| GIMPLE after every tree pass, one file each | `-fdump-tree-all` |
| GIMPLE after the last tree pass | `-fdump-tree-optimized` |
| one pass with detail | `-fdump-tree-vect-details`, `-fdump-tree-einline`, `-fdump-tree-vrp1` (names from `-fdump-passes`) |
| interprocedural decisions | `-fdump-ipa-inline`, `-fdump-ipa-cp`, `-fdump-ipa-all` |
| RTL after expansion, or after every RTL pass | `-fdump-rtl-expand`, `-fdump-rtl-all` |
| send a dump to the terminal instead of a file | append `=stdout` or `=stderr`: `-fdump-tree-optimized=stderr` |
| time and memory per pass | `-ftime-report`, `-fmem-report` |

`g++ -O2 -fdump-tree-optimized=stderr` on `int square(int x) { return x * x; }` printed (GCC 16.2;
the header comment and a debug-marker line are left out here):

```text
int square (int x)
{
  int _2;

  <bb 2> [local count: 1073741824]:
  _2 = x_1(D) * x_1(D);
  return _2;
}
```

`<bb 2>` is a basic block with its profile count estimate, `x_1(D)` the SSA name for the parameter's
incoming value, `_2` a compiler temporary.

### Clang: LLVM IR and the pass pipeline

Clang's front end produces **LLVM IR**: typed, SSA-form, the same language for every target. The
middle end is a pipeline of passes over that IR; the back end selects instructions (SelectionDAG or
GlobalISel) into **MIR**, allocates registers and emits the object. (MLIR is a separate LLVM project:
a framework for building multi-level IRs, used by Flang and by domain-specific compilers. Clang's
C++ pipeline does not go through it.)

| Goal | Command |
|---|---|
| IR after optimisation | `clang++ -O2 -S -emit-llvm -o - x.cpp` |
| IR as the front end emitted it, before any pass | `clang++ -O1 -S -emit-llvm -Xclang -disable-llvm-passes -o x.ll x.cpp` |
| which passes run, in order | `clang++ -O2 -Xclang -fdebug-pass-manager -c x.cpp`; the pipeline as one string: `-mllvm -print-pipeline-passes` |
| IR after one pass, or whenever a pass changes it | `-mllvm -print-after=instcombine`; `-mllvm -print-changed=quiet` |
| run passes by hand on an IR file | `opt -passes='default<O2>' -S x.ll -o y.ll`; a chosen list: `opt -passes='sroa,instcombine,simplifycfg' -S x.ll`; `opt -print-passes` lists the names |
| nested pass managers | `opt -passes='function(loop(licm))'`; `-debug-pass-manager` prints the execution order |
| remarks from `opt` | `-pass-remarks=<regex>`, `-pass-remarks-missed=<regex>`, `-pass-remarks-output=<file>` |
| IR to assembly | `llc -O2 -mcpu=skylake x.ll -o x.s` |
| find the pass that breaks a program | `-mllvm -opt-bisect-limit=<n>` runs only the first `n` optional passes and prints each ("BISECT: running pass (5) inferattrs on [module]"); bisect on `n` |
| time per pass | `-ftime-report`; per translation unit as a trace: `-ftime-trace` |

The `-O2` pipeline in outline (LLVM's optimisation pipeline uses the new pass manager; target code
generation still uses the legacy one, per "Using the New Pass Manager"):
module-level simplification (inference of attributes, global optimisation, interprocedural constant
propagation), then the inliner working bottom-up over the call graph with a function simplification
pipeline run on each function as it goes (SROA, early CSE, jump threading, instruction combining,
CFG simplification, loop rotation, LICM, GVN, dead-store elimination, and others), then module
optimisation: loop vectorisation, SLP vectorisation, loop unrolling, and final clean-up. LTO runs a
shortened pre-link pipeline per module and a link-time pipeline over the merged or imported IR.

Reading IR, the minimum: `define` a function; `%name` a local SSA value; `alloca` a stack slot
(gone after SROA/mem2reg if the object did not need memory); `load`/`store` memory access with its
`align`; `getelementptr` address arithmetic (no memory access); `phi` the merge of values at a join;
`br`, `switch`, `ret` terminators; `call`/`invoke` (the latter with an exception edge); flags such as
`nsw`/`nuw` ("no signed/unsigned wrap": the result is poison on overflow, which is how signed
overflow being undefined reaches the optimiser), `noundef`, `nonnull`, `noalias`, and metadata
`!tbaa` (type-based aliasing), `!prof` (profile weights), `!dbg` (locations).

## 4. Undefined behaviour is an input to the optimiser

The optimiser assumes that the program never executes undefined behaviour and uses that to prove
facts. The functions below compile without a warning under `-Wall -Wextra -Wpedantic` on both
compilers; each is wrong for some input, and the generated code shows what was assumed.

```cpp
// C++17
// Every function below is wrong for some input. The comments say what GCC 16.2 and Clang 23.1
// generate at -O2; none of it is a compiler bug.
#include <cstddef>

// 1. Signed overflow "cannot happen", so x + 1 > x is always true.
bool next_is_larger(int x) {
    return x + 1 > x;
}

// 2. A dereference "proves" the pointer is not null, so the later check is dead code.
int read_then_check(const int* p) {
    const int value = *p;
    if (p == nullptr) {
        return -1;
    }
    return value;
}

// 3. An int and a float "cannot" share storage, so the store to *f cannot change *i.
int store_both(int* i, float* f) {
    *i = 1;
    *f = 0.0F;
    return *i;
}

// 4. Reading table[4] is out of bounds, so the loop "must" return before i reaches 4.
int table[4];
bool contains(int value) {
    for (std::size_t i = 0; i <= 4; ++i) {
        if (table[i] == value) {
            return true;
        }
    }
    return false;
}

// 5. A shift by the width of the type or more is undefined, so the compiler emits the bare
//    instruction; x86 masks the count to five bits, so by_count(1, 32) returns 1 there, not 0.
unsigned by_count(unsigned value, unsigned count) {
    return value << count;
}
```

This block is compiled, not run. Generated code at `-O2` (x86-64, Compiler Explorer, 2026-11-26):

| Function | GCC 16.2 | Clang 23.1 | With the flag that removes the assumption (GCC 16.2) |
|---|---|---|---|
| `next_is_larger` | `mov eax, 1; ret` | `mov al, 1; ret` | `-fwrapv`: `cmp edi, 2147483647; setne al` |
| `read_then_check` | `mov eax, [rdi]; ret` (no check) | the same | `-fno-delete-null-pointer-checks`: `test rdi, rdi; je ...` is back |
| `store_both` | returns the constant 1 without reloading `*i` | the same | `-fno-strict-aliasing`: `mov eax, [rdi]` after the two stores |
| `contains` | `mov eax, 1; ret`: always true, the table is never read | compares four elements with SSE, then reads `table+16`, one element past the end | `-fno-aggressive-loop-optimizations`: a five-iteration loop that reads past the end |
| `by_count` | `sal eax, cl` | `shl eax, cl` | none: the instruction's behaviour is the result |

Consequences for engineering:

- **A check written after the undefined operation is not a check.** Test before: compare against
  `INT_MAX` before adding, test the pointer before dereferencing, validate the index before the
  loop. Overflow checks belong in `__builtin_add_overflow` and its siblings (GCC, Clang), or in
  unsigned arithmetic, which wraps by definition.
- **The effect is not local and not stable.** `contains` returns a different answer on the two
  compilers, both legal. An upgrade, a new inlining decision or LTO can change which assumption is
  used. "It works at `-O0`" and "it worked with the old compiler" are symptoms, not evidence.
- **The flags in the last column define the behaviour for the whole build** and can be a deliberate
  policy (`-fwrapv` and `-fno-strict-aliasing` are used by large code bases), at the price of the
  optimisations they forbid: loops with signed induction variables are harder to vectorise under
  `-fwrapv`, and every store through a pointer forces reloads under `-fno-strict-aliasing`. They are
  also a diagnostic: if a miscompilation disappears with one of them, the source has that class of
  bug.
- **Find it with tools, in tests.** Run for this file with `-O1 -g -fsanitize=undefined,address`:
  Clang 23.1 reported case 1 ("signed integer overflow: 2147483647 + 1 cannot be represented in type
  'int'"), case 4 ("index 4 out of bounds for type 'int[4]'") and case 5 ("shift exponent 32 is too
  large for 32-bit type 'unsigned int'"); GCC 16.2 reported cases 4 and 5 but **not** case 1, at
  `-O1` and at `-O0` alike: it folds `x + 1 > x` to `true` before the check is inserted. Case 2 is
  what the `null` check of UBSan is for. For case 3, Clang 23.1 with `-fsanitize=type`
  (TypeSanitizer) reported "type-aliasing-violation ... WRITE of size 4 ... with type float accesses
  an existing object of type int" at `-O0` and nothing at `-O1`. A sanitizer sees only the inputs
  the tests supply and only what the compiler left for it to check: run sanitizer builds at low
  optimisation and on more than one compiler.
- Up to C++23 a program that reaches undefined behaviour has no requirements at all, including for
  what happened before; the C++26 draft adds "erroneous behaviour" for reads of uninitialised
  automatic variables. The kit's notes on this are in
  `.claude/skills/advanced-cpp-engineering/references/compiler-internals.md`.

## 5. When the question is "did my change do anything?"

1. Compile the function before and after on the project's compiler and flags; diff the assembly
   (Compiler Explorer's diff view, or `objdump -d --no-show-raw-insn --no-addresses` output of the
   two objects through `diff`; `--no-addresses` keeps the diff free of address noise).
2. If it differs, say what changed in terms of section 1's list (a call gone, a load hoisted, a
   vector width).
3. Ask the compiler why, with remarks for the pass concerned.
4. Measure on the target with counters that correspond to the mechanism (branch misses for layout,
   instructions and cycles for inlining, cache misses for a data-layout change), then the latency
   distribution.
5. Keep the evidence with the change: the flags, the compiler version, the before-and-after numbers.
   Codegen is specific to the compiler version; a hint that helped on GCC 13 is re-checked on 16.

## Sources

- GCC 16.2 manual: Developer Options (`-fdump-tree-*`, `-fdump-rtl-*`, `-fdump-ipa-*`,
  `-fdump-passes`, `-fopt-info`, `-fsave-optimization-record`, the `=stdout`/`=stderr` suffix,
  `-ftime-report`), Code Gen Options (`-fverbose-asm`, `-fwrapv`), Optimize Options
  (`-fdelete-null-pointer-checks`, `-fstrict-aliasing`, `-faggressive-loop-optimizations`); GCC
  Internals manual, "GIMPLE", "RTL", "Link Time Optimization".
- LLVM 23.1 documentation: llvm-mca command guide (options, code regions, "Known limitations" of the
  simulated pipeline, the load/store unit), opt command guide, "Using the New Pass Manager",
  "Remarks" (opt-viewer), "Using -opt-bisect-limit to debug optimization errors", llvm-objdump
  command guide, LLVM Language Reference (instruction and attribute names); mlir.llvm.org.
- Clang 23.1 Users Manual: "Options to Emit Optimization Reports", `-fsave-optimization-record`,
  `-fdiagnostics-show-hotness`, `-fsanitize=type`.
- GNU binutils 2.47 manual: objdump (`-d`, `-S`, `-l`, `-C`, `-M`, `--disassemble=`,
  `--no-show-raw-insn`, `--visualize-jumps`).
- Microsoft Learn: `/FA`, DUMPBIN options.
- Compiler Explorer: API listing of compilers and tools, and the runs quoted above (2026-11-26).
