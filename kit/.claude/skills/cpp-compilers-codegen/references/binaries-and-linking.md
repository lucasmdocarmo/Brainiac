# Binaries and linking

What is inside an ELF file, the tools that read it, how static and dynamic linking work and what each
costs at run time, the linkers, and where PE/COFF and Mach-O differ. Checked on 2026-11-26 against the
GNU binutils 2.47 manual (ld and the utilities), the Linux man pages (elf(5), ld.so(8), ldd(1)), the
GCC 16.2 manual, the `ld.lld` 23 and mold 3.0 manual pages, Microsoft Learn and each library's
repository. The example program was compiled without warnings and run on GCC 16.2, Clang 23.1 and
MSVC 19.51 and under ASan and UBSan. The tool outputs quoted were produced on Compiler Explorer, which
offers `readelf`, `nm`, `ldd`, `strings` and `bloaty` as tools; other commands were not executed.

## 1. What an ELF file contains

An ELF file has two views of the same bytes (elf(5)):

- **Sections**, for the linker and for tools: named pieces with a type and flags, listed in the
  section header table. A relocatable object (`.o`) is all sections.
- **Segments**, for the loader: the program header table says which byte ranges to map, where and
  with which permissions. Several sections go into one segment. The kernel and the dynamic loader
  use only this view; a fully stripped binary can lose its section headers and still run.

| Section | Contents | In memory |
|---|---|---|
| `.text` (and `.text.hot`, `.text.unlikely`, `.text.startup`) | machine code | read + execute |
| `.rodata` | constants, string literals, `constexpr` tables, vtables in non-PIC code | read-only |
| `.data.rel.ro` | data that is constant after relocation: vtables and constant pointers in PIC code | writable during start-up, then read-only under RELRO |
| `.data` | initialised writable variables | read + write |
| `.bss` | zero-initialised variables: occupies no bytes in the file | read + write |
| `.tdata`, `.tbss` | initial image of `thread_local` variables | copied per thread |
| `.init_array`, `.fini_array` | pointers to functions run before `main` (dynamic initialisers) and at exit | |
| `.plt`, `.plt.sec`, `.got`, `.got.plt` | stubs and address tables for calls and data in other modules (section 4) | |
| `.dynamic`, `.dynsym`, `.dynstr`, `.gnu.hash`, `.rela.dyn`, `.rela.plt`, `.gnu.version*` | what the dynamic loader needs: dependencies, exported and imported symbols, relocations | read-only |
| `.symtab`, `.strtab` | the full symbol table, for debuggers and profilers; not needed to run; removed by `strip` | not loaded |
| `.eh_frame`, `.eh_frame_hdr`, `.gcc_except_table` | unwind tables and exception landing-pad tables: used by exceptions, and by debuggers and profilers to walk stacks without frame pointers | read-only |
| `.debug_*` | DWARF debug information | not loaded |
| `.note.gnu.build-id`, `.note.gnu.property`, `.comment` | build identifier, feature notes (CET/BTI), compiler version strings | |

Segments of a small position-independent executable (`g++ -O2 -fPIE -pie -Wl,-z,relro,-z,now`,
`readelf -lW`, GCC 16.2 on Compiler Explorer; addresses and sizes removed):

```text
PHDR, INTERP                 the program headers; the path of the dynamic loader
LOAD  R                      ELF header, dynamic symbol tables, relocations
LOAD  R E                    code
LOAD  R                      read-only data, unwind tables
LOAD  RW                     .init_array, .dynamic, .got, .data, .bss
DYNAMIC                      the .dynamic array
TLS                          the thread-local initial image
GNU_EH_FRAME                 where .eh_frame_hdr is
GNU_STACK  RW                the stack is not executable
GNU_RELRO                    the part of the RW segment to make read-only after relocation
```

**Symbols** have a binding (`LOCAL`, `GLOBAL`, `WEAK`), a type (`FUNC`, `OBJECT`, `TLS`, `IFUNC`,
`NOTYPE`), a visibility (`DEFAULT`, `HIDDEN`, `PROTECTED`, `INTERNAL`) and a section. C++ adds two
habits: inline functions, templates and vtables are emitted in every object that needs them as
**COMDAT groups** with weak symbols, and the linker keeps one copy; names are mangled (Itanium ABI),
so tools need `-C` or `c++filt`.

**Relocations** are the linker's and loader's to-do list: "put the address of symbol S (plus A) at
offset O, computed in this way". Those resolved at link time disappear; those left for run time are
in `.rela.dyn` and `.rela.plt`. A PIE or shared library with many pointers in initialised data
(vtables, arrays of string pointers) has one `R_X86_64_RELATIVE` relocation per pointer, processed at
every start; `-Wl,-z,pack-relative-relocs` (GNU ld and lld; the C library's loader must understand
`DT_RELR`) stores them compactly in a `DT_RELR` table.

## 2. The tools

| Question | Command |
|---|---|
| what kind of file is it | `file app`; `readelf -hW app` (type `EXEC`, `DYN`, `REL`; machine; entry point) |
| sections and their sizes | `readelf -SW app`; `size -A app` (per section), `size app` (text, data, bss totals) |
| segments and permissions | `readelf -lW app` |
| what does it need at run time | `readelf -dW app` (`NEEDED`, `RUNPATH` or `RPATH`, `SONAME`, `FLAGS`); `objdump -p app` |
| which libraries will actually be loaded | `ldd app`. **Not on an untrusted file**: ldd(1) warns that it may execute code from the file and gives `objdump -p app \| grep NEEDED` as the safe alternative |
| symbols | `nm -C app` (all), `nm -D -C lib.so` (dynamic only), `nm -C --defined-only`, `nm -u` (undefined), `nm -S --size-sort -C app` (largest last); `readelf -sW --dyn-syms lib.so` |
| what a symbol-type letter means | `T`/`t` code, global/local; `D`/`d` initialised data; `B`/`b` bss; `R`/`r` read-only data; `W`/`w` and `V`/`v` weak; `U` undefined; `i` indirect function (IFUNC); `u` unique global |
| relocations | `readelf -rW app` |
| notes: build id, properties | `readelf -nW app` |
| a section's bytes as text | `readelf -p .comment app`; `strings -a app` |
| disassembly | `objdump -d -C --no-show-raw-insn app` (`references/reading-compiler-output.md`) |
| demangle | `c++filt _ZN4Book3addERK5Order`; most tools take `-C` |
| DWARF | `readelf --debug-dump=info app`; `llvm-dwarfdump app` |
| where the bytes go | `bloaty app -d sections`; `bloaty app -d compileunits` or `-d symbols` (needs symbols or debug info); `bloaty new -- old` for a size diff |
| split debug information out | `objcopy --only-keep-debug app app.debug`, `strip --strip-debug app` (or `--strip-unneeded`), `objcopy --add-gnu-debuglink=app.debug app` |
| edit run-time search path after the fact | `patchelf --set-rpath '$ORIGIN/../lib' app` (NixOS patchelf; not part of binutils) |
| struct layout from debug info | `pahole -C Order app` |

LLVM ships equivalents that also read PE/COFF and Mach-O: `llvm-readelf`, `llvm-nm`, `llvm-objdump`,
`llvm-objcopy`, `llvm-strip`, `llvm-size`, `llvm-symbolizer`. `eu-readelf` and friends come from
elfutils.

Bloaty (github.com/google/bloaty; ELF and Mach-O, with PE/COFF and WebAssembly marked experimental;
latest tagged release 1.1, from 2020, development continues on the main branch) on the example of
section 4:

```text
    FILE SIZE        VM SIZE
 --------------  --------------
  37.0%  8.58Ki   0.0%       0    [Unmapped]
  13.7%  3.18Ki   0.0%       0    .debug_info
   4.3%    1024   0.0%       0    .symtab
   2.7%     640  16.3%     576    .dynamic
 100.0%  23.2Ki 100.0%  3.45Ki    TOTAL
```

"VM size" is what is mapped at run time; "file size" includes symbols and debug information. A size
budget for the hot path is about the VM size of the text that is executed, not the file.

**Libraries for reading and writing binaries from C++** (when a tool is not enough):

| Library | Version checked | Scope, from its own README |
|---|---|---|
| LIEF (lief.re, Apache-2.0) | 1.0.0, July 2026 | "parse, modify and abstract" ELF, PE and Mach-O (and more); C++, Python and Rust APIs |
| ELFIO (github.com/serge1/ELFIO, MIT) | release 3.12, August 2023; the repository has later commits | header-only C++ reader and writer for ELF files |

Neither is needed to build or ship a program; they are for build tooling, binary audits and tests
that assert properties of an artifact (no executable stack, expected `NEEDED` list, section sizes).

## 3. Static and dynamic linking

| | Static (`-static`, or static libraries into a dynamic executable) | Dynamic (shared libraries) |
|---|---|---|
| calls between modules | direct `call`; inlinable with LTO | through the PLT/GOT; never inlined across the boundary |
| start-up | no symbol lookup; a static PIE still self-relocates | the loader maps each library, resolves symbols, runs relocations and initialisers |
| deployment | one file; the library versions are fixed at link time | libraries can be replaced without relinking; a security fix needs no rebuild |
| memory | each process image carries its own copy | text pages shared between processes |
| failure mode | none at load time | missing library or symbol version at start, or at first call with lazy binding |

For a latency-critical service the usual choice is: link the performance-critical code and its
dependencies statically into one executable with LTO, link the C library dynamically, bind
everything at start-up.

Static linking **of glibc itself** has documented limits. Linking a program that calls
`getaddrinfo` with `-static` on GCC 16.2 printed: "warning: Using 'getaddrinfo' in statically
linked applications requires at runtime the shared libraries from the glibc version used for
linking". Name-service lookups, `dlopen` and `iconv` load shared objects at run time even in a
static glibc binary. Fully static binaries are the normal case with musl; test that the allocator
and DNS behaviour of musl suit the workload before choosing it for that reason.

`-static-pie` (GCC and Clang drivers; needs a C library built with static-PIE support) produces a
static executable that is still position-independent, so it gets address-space randomisation
without a dynamic loader. Not built here: the Compiler Explorer GCC installation could not link one.

### Link order and archives

- A static library (`.a`) is an archive of objects with an index. The linker pulls in a member only
  if it defines a symbol that is undefined **at that point** of the command line. GNU ld makes a
  single pass, left to right: a library must come after the objects and libraries that use it
  (`main.o -lfeed -lcore` when `feed` uses `core`). lld remembers the symbol tables of archives it
  has seen and resolves later references to earlier archives, so, as lld's documentation warns, the
  same command line can succeed with lld and fail with GNU ld, or pick different members.
  `-Wl,--warn-backrefs` makes lld report those cases.
- Circular dependencies between archives: `-Wl,--start-group -la -lb -Wl,--end-group` rescans the
  group until nothing new resolves.
- A member that nothing references is not linked, including its static initialisers: a
  self-registering factory in a static library silently disappears. Use `-Wl,--whole-archive -lplugins
  -Wl,--no-whole-archive`, an object library in CMake, or an explicit registration call.
- `-Wl,--as-needed` records a `DT_NEEDED` entry only for shared libraries that satisfy a reference.
- `-Wl,--no-undefined` (`-z defs`) makes an undefined symbol in a shared library a link error
  instead of a start-up error.
- `-Wl,-Map=app.map` writes the link map: which object every section came from, and what
  `--gc-sections` removed.

## 4. Dynamic linking in detail: GOT, PLT, binding, TLS

```cpp
// C++17
#include <cstdint>
#include <cstdio>

#if defined(__GNUC__)
#  define APP_EXPORT [[gnu::visibility("default")]]
#  define APP_LOCAL [[gnu::visibility("hidden")]]
#  define APP_NOINLINE [[gnu::noinline]]
#else
#  define APP_EXPORT
#  define APP_LOCAL
#  define APP_NOINLINE __declspec(noinline)
#endif

// Exported: in a shared library another module may call it, and (on ELF) may replace it.
APP_EXPORT APP_NOINLINE std::uint32_t checksum_step(std::uint32_t state, std::uint32_t value) {
    return (state ^ value) * 16777619U;
}

// Hidden: bound inside this module at link time; calls to it never go through the PLT.
APP_LOCAL APP_NOINLINE std::uint32_t mix_step(std::uint32_t state, std::uint32_t value) {
    return (state + value) * 2654435761U;
}

// One variable per thread. How it is addressed depends on the TLS model.
thread_local std::uint64_t calls_on_this_thread = 0;

APP_EXPORT std::uint32_t checksum(const std::uint32_t* values, int count) {
    std::uint32_t state = 2166136261U;
    for (int i = 0; i < count; ++i) {
        state = checksum_step(state, values[i]);  // exported callee
        state = mix_step(state, values[i]);       // hidden callee
    }
    ++calls_on_this_thread;
    return state;
}

int main() {
    const std::uint32_t values[4] = {1, 2, 3, 4};
    const std::uint32_t first = checksum(values, 4);
    const std::uint32_t second = checksum(values, 4);
    std::printf("checksum %08x, calls on this thread %llu\n", static_cast<unsigned>(first),
                static_cast<unsigned long long>(calls_on_this_thread));
    return (first == second && calls_on_this_thread == 2) ? 0 : 1;
}
```

What GCC 16.2 `-O2` emits inside `checksum` for the two calls and the thread-local increment
(x86-64, Compiler Explorer):

| Flags | Call to exported `checksum_step` | Call to hidden `mix_step` | `++calls_on_this_thread` |
|---|---|---|---|
| none (non-PIC executable) or `-fPIE` | `call checksum_step` | `call mix_step` | `add QWORD PTR fs:calls_on_this_thread@tpoff, 1` (local-exec: one instruction) |
| `-fPIC` | `call checksum_step@PLT` | `call mix_step` | `lea rdi, calls_on_this_thread@tlsgd[rip]` + `call __tls_get_addr@PLT` (general-dynamic) |
| `-fPIC -fno-plt` | `call [QWORD PTR checksum_step@GOTPCREL[rip]]` | `call mix_step` | the same, with `__tls_get_addr` called through the GOT |
| `-fPIC -fno-semantic-interposition` | `call checksum_step (.localalias)`: a direct call to a local alias | `call mix_step` | general-dynamic |
| `-fPIC -ftls-model=initial-exec` | `@PLT` | direct | `mov rax, calls_on_this_thread@gottpoff[rip]` + `add QWORD PTR fs:[rax], 1` |
| `-fPIC -mtls-dialect=gnu2` | `@PLT` | direct | `lea rax, calls_on_this_thread@TLSDESC[rip]` + `call [rax+...@TLSCALL]` + `add QWORD PTR fs:[rax], 1` (TLS descriptors) |

Reading the table:

- **GOT**: a table of addresses filled in by the loader; position-independent code reaches symbols
  of other modules through it. **PLT**: a stub per imported function that jumps through a GOT slot.
- **Lazy binding** (the default per the ld manual: `-z lazy`): a PLT slot first points at the
  resolver, and the first call of each function does the symbol lookup. That first call costs a hash
  lookup across the loaded libraries, on whichever request happens to make it: a latency outlier at
  an arbitrary moment. **`-Wl,-z,now`** (or the environment variable `LD_BIND_NOW`, ld.so(8)) resolves
  everything at start-up; with `-z relro` the GOT is then made read-only ("full RELRO"). The quoted
  build shows `BIND_NOW` and `FLAGS_1: NOW PIE` in `readelf -d`.
- **Interposition**: on ELF the first definition of a default-visibility symbol in load order wins for
  every module, which is how `LD_PRELOAD` replaces `malloc`. The price is in the `-fPIC` row: a
  library's own calls to its exported functions go through the PLT and are not inlined by GCC.
  Hidden visibility, `-fno-semantic-interposition`, `-Wl,-Bsymbolic-functions` ("bind references to
  global function symbols to the definition within the shared library", ld manual) or
  `protected` visibility each remove it. `-Bsymbolic` for all symbols can break code that compares
  addresses of functions or relies on one copy of a global across modules.
- **Thread-local storage models** (`-ftls-model=`, GCC manual: `global-dynamic`, `local-dynamic`,
  `initial-exec`, `local-exec`; "the default without `-fpic` is `initial-exec`; with `-fpic` the
  default is `global-dynamic`", and the compiler may pick a cheaper one for symbols it knows are
  local). In an executable a `thread_local` is one instruction with an `fs:`-relative address. In a
  shared library that may be loaded with `dlopen`, each access calls `__tls_get_addr`.
  `initial-exec` is meant for a library that is loaded at start-up: it relies on the thread-local
  block being placed at a fixed offset from the thread pointer when the program starts, which a
  later `dlopen` cannot always provide. TLS descriptors (`-mtls-dialect=gnu2` on x86-64) are the
  alternative access sequence shown in the last row.
  C++ adds its own cost on top: a `thread_local` with a dynamic initialiser or a non-trivial
  destructor is accessed through a wrapper that checks whether it has been initialised;
  `constinit thread_local` removes the wrapper check (GCC 16.2: an `extern thread_local
  std::string` is read through a call to its "thread-local initialization routine"; an
  `extern constinit thread_local int` is one `fs:`-relative load).
- A function-pointer or virtual call into another module is an ordinary indirect call; the PLT is
  involved only in direct calls by name.

### Where the loader looks: RPATH and RUNPATH

The search order for a needed library (ld.so(8)): the `DT_RPATH` of the binary if it has no
`DT_RUNPATH`; then `LD_LIBRARY_PATH` (ignored in secure-execution mode); then `DT_RUNPATH`; then
`/etc/ld.so.cache`; then the default directories.

- `-Wl,-rpath,'$ORIGIN/../lib'` writes one of the two tags. Which one depends on the linker's
  default for new dynamic tags: `--enable-new-dtags` gives `DT_RUNPATH`, `--disable-new-dtags`
  gives `DT_RPATH`. The GNU ld manual says new tags are off by default; distributions commonly build
  their linker with them on. State the option explicitly and check with `readelf -d app`.
- The two differ in more than priority: ld.so(8) says `DT_RUNPATH` directories "are searched only to
  find those objects required by DT_NEEDED (direct dependencies) entries and do not apply to those
  objects' children", unlike `DT_RPATH`. A plugin's own dependencies are not found through the
  executable's RUNPATH.
- `$ORIGIN` expands to the directory of the object that contains the tag: the way to make an
  installation relocatable. `LD_LIBRARY_PATH` is for development, not for deployment.
- **`LD_DEBUG`** (ld.so(8)) prints what the loader does, to standard error: `LD_DEBUG=libs ./app`
  (search paths tried), `files`, `symbols`, `bindings` (which definition each symbol was bound to:
  this is how to see an interposition), `reloc`, `statistics` (relocation counts and start-up time
  spent in the loader), `versions`, `unused`, `all`, `help`.
- Symbol versions (`GLIBC_2.34` and the like) are how one library file serves binaries linked against
  different releases. "version `GLIBC_2.38' not found" means the binary was built against a newer
  glibc than the one on the target: build on the oldest supported distribution, or use a sysroot or a
  cross toolchain that targets an older glibc (`references/templates-modules-cross.md`).

## 5. The linkers

| Linker | Selected with | State on 2026-11-26 |
|---|---|---|
| GNU ld (`ld.bfd`) | the default of GCC on Linux; `-fuse-ld=bfd` | binutils 2.47 documentation; full linker-script support; LTO through the plugin interface; no identical-code folding |
| gold (`ld.gold`) | `-fuse-ld=gold` | **deprecated**: the binutils 2.44 announcement removed it from the default source tarball and states it will be dropped unless maintainers appear. Do not adopt it; move builds that depend on it |
| lld (`ld.lld`) | `-fuse-ld=lld` | part of LLVM 23.1; ELF, COFF (`lld-link`), Mach-O (`ld64.lld`), WebAssembly; multi-threaded; drives LLVM LTO; `--icf`, `--symbol-ordering-file`, call-graph ordering |
| mold | `-fuse-ld=mold` (Clang; GCC 12.1 and later) | 3.0.0, October 2026; multi-threaded, built for link speed; its manual says it supports only "a very limited set of linker script features"; `--icf`, `--gc-sections`, `--emit-relocs`, `--separate-debug-file` |

GCC 16's `-fuse-ld=` also accepts `wild`; that linker was not examined for this file.

- A faster linker shortens the edit-build-test cycle. The run-time performance of the result does
  not depend on which linker made it, except through features: LTO, ICF, section ordering,
  `--gc-sections`, relocation packing.
- Switching linkers can expose latent errors (archive order, duplicate symbols that one linker
  tolerated, reliance on GNU ld's section order). Run the full test suite when switching.
- **Linker scripts in outline.** A script tells GNU ld (and, mostly, lld) how to map input sections
  to output sections and segments: `MEMORY` regions, `SECTIONS` with patterns such as
  `*(.text.hot .text.hot.*)`, `KEEP(...)` to protect a section from `--gc-sections`, assignments that
  define symbols (`__start_mysec`), and `PROVIDE`. Hosted Linux programs almost never need a full
  one; the cases that do come up are an **implicit** script fragment passed as an extra input (GNU ld
  manual: a script given as a file augments the default) to order or align a section, and symbol
  **version scripts** (`-Wl,--version-script=lib.map`) that define a shared library's exported API.
  Bare-metal targets need a complete script: `.claude/skills/cpp-embedded-baremetal/references/startup-and-linker-scripts.md`.
- For a `section("name")` whose name is a valid C identifier, the linker provides `__start_name` and
  `__stop_name`; with `--gc-sections` a reference to them keeps the sections (ld manual). This is the
  standard way to build a registry at link time; mark the entries `[[gnu::used]]` (and
  `[[gnu::retain]]` where supported) or the compiler discards them first.

## 6. PE/COFF and Mach-O in outline

| | ELF (Linux, BSD) | PE/COFF (Windows) | Mach-O (macOS, iOS) |
|---|---|---|---|
| exports | every non-hidden symbol by default | nothing by default: `__declspec(dllexport)` or a `.def` file | every non-hidden symbol by default |
| imports | bound by name across all loaded modules: interposable | bound to a named DLL through an import library; the import address table holds the pointers | bound to a named library (two-level namespace) |
| call into another module | PLT stub + GOT slot, or GOT-indirect with `-fno-plt` | indirect call through the import address table (`__declspec(dllimport)` lets the compiler emit it directly) | stub + pointer table |
| unwinding data | `.eh_frame` (DWARF CFI) | `.pdata`/`.xdata` tables on x64 | compact unwind + `__eh_frame` |
| debug information | DWARF in the file or split (`.dwo`, `.debug` files) | separate PDB file | DWARF in the objects, collected into a `.dSYM` bundle by `dsymutil` |
| tools | binutils, LLVM tools | `dumpbin` (`/HEADERS`, `/IMPORTS`, `/EXPORTS`, `/DEPENDENTS`, `/DISASM`), `link`, `lib`, `editbin`; LLVM tools | `otool`, `nm`, `dyld_info`; LLVM tools |
| dead-code removal / folding | `--gc-sections`, `--icf` (lld, mold) | `/OPT:REF`, `/OPT:ICF` over COMDATs (`/Gy`, `/Gw`) | `-dead_strip`; per lld's Mach-O notes it works on whole sections of each object unless the object was built with subsections-via-symbols |

Consequences for portable C++: design the export surface explicitly (hidden visibility on ELF and
Mach-O plus an export macro gives the Windows model everywhere, and the faster code); do not rely on
ELF interposition for behaviour; expect `inline` variables and template statics to be one object
per process on ELF but one per DLL on Windows unless exported.

The Mach-O column is from LLVM's lld Mach-O documentation and general platform knowledge; Apple's
own linker documentation was not fetched for this file, so treat that column as an outline to verify
on the platform.

## 7. Checklist for a release binary

- `readelf -hW`: the expected type (`DYN` for a PIE) and machine.
- `readelf -dW`: the `NEEDED` list is exactly what is intended (no stray library from a transitive
  flag); `RUNPATH` holds `$ORIGIN`-relative paths or nothing, never a build directory (the quoted
  Compiler Explorer build has an `RPATH` into the compiler's own directory, as a development
  toolchain typically adds); `BIND_NOW` present for latency-critical services.
- `readelf -lW`: `GNU_STACK` without `E`; `GNU_RELRO` present.
- `nm -D --defined-only -C` on a shared library: only the intended API is exported.
- `readelf -SW | grep debug`: debug sections are where the release process wants them (split out
  and archived with the build id from `readelf -n`, not discarded).
- `bloaty` or `size` compared with the previous release: a jump in text size is a regression to
  explain (a new template instantiation set, a lost `--gc-sections`).
- `LD_DEBUG=statistics ./app` once: the relocation count and loader time at start-up.
- `perf stat -e iTLB-load-misses,L1-icache-load-misses` on the workload when the layout changed.

## Sources

- elf(5), ld.so(8), ldd(1): Linux man-pages (man7.org).
- GNU ld manual, binutils 2.47: Options (`-z lazy`, `-z now`, `-z relro`, `-z pack-relative-relocs`,
  `--enable-new-dtags`, `-Bsymbolic`, `-Bsymbolic-functions`, `--as-needed`, `--start-group`,
  `--gc-sections`, `--no-undefined`, `-rpath`), Scripts; GNU binutils manual (readelf, nm, objdump,
  objcopy, strip, size, strings, c++filt). binutils 2.44 release announcement on gold
  (gnu.org/software/binutils).
- GCC 16.2 manual: Code Gen Options (`-fpic`, `-fpie`, `-fno-plt`, `-ftls-model`, `-fvisibility`),
  Link Options (`-fuse-ld=`, `-static-pie`), x86 Options (`-mtls-dialect`).
- `ld.lld` manual page (release/23.x); lld.llvm.org (ELF, COFF and Mach-O pages); mold manual page
  (`docs/mold.md`) and README, release 3.0.0.
- Microsoft Learn: "PE Format", DUMPBIN options, `/OPT`.
- Repositories: google/bloaty, lief-project/LIEF (release 1.0.0), serge1/ELFIO (release 3.12).
- Compiler Explorer runs with GCC 16.2 (assembly per flag set, `readelf`, `nm`, `ldd`, `bloaty`),
  2026-11-26.
