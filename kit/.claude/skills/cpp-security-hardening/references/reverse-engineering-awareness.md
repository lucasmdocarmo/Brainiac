# Reverse-engineering awareness: what a shipped C++ binary tells its reader

Checked on 2026-11-30 against the GCC 16.2 manual (`-fno-rtti`, `-fvisibility`,
`-ffile-prefix-map`, `-frecord-gcc-switches`), the binutils manual pages (`strings(1)`, `strip(1)`,
`nm(1)`, `readelf(1)`), Microsoft Learn (`/GR`, `/PDBALTPATH`) and reproducible-builds.org. The
program below compiles without warnings and runs on GCC 16.2, Clang 23.1 (both standard
libraries) and MSVC 19.51; the tables were produced with Compiler Explorer's `strings` and `nm`
tools on the GCC and Clang builds. This is defensive material: what leaks, why it matters, and
what the build can do about it. How to keep debug information out of the binary while keeping it
for crash analysis is in `.claude/skills/cpp-debugging/references/core-dumps-and-debug-info.md`.

## 1. The threat model in one paragraph

Anyone who holds the binary can read it: a customer site, a leaked build artefact, a core dump,
a container image pushed to the wrong registry. Disassemblers and decompilers recover control
flow from any binary; symbols, type names and strings only make it faster. So the goal is not to
make reading impossible. It is (1) that nothing in the binary is a secret, (2) that it does not
hand an attacker a map of internals for free, and (3) that the build does not leak the build
machine. A licence check or a "hidden" feature flag inside a client binary is a patch away from
being bypassed; a decision that must hold belongs on a machine the attacker does not control.

## 2. What a release build exposed, measured

<!-- test: gcc | -O2 -g0 -s -fno-rtti -DNDEBUG | expect /102.6371/ | exit 0 -->
```cpp
// C++20
#include <cassert>
#include <cstdio>
#include <memory>
#include <stdexcept>
#include <string>

namespace pricing {
class Model {
public:
    virtual ~Model() = default;
    virtual double quote(double mid) const = 0;
};
class SpreadModel final : public Model {
public:
    explicit SpreadModel(double spread) : spread_(spread) {}
    double quote(double mid) const override { return mid + spread_; }
private:
    double spread_;
};
}  // namespace pricing

double apply_secret_markup(double price) {
    if (price < 0.0) { throw std::invalid_argument("apply_secret_markup: negative price"); }
    assert(price < 1e9 && "price out of range");
    return price * 1.0137;
}

int main(int argc, char**) {
    const std::unique_ptr<pricing::Model> model = std::make_unique<pricing::SpreadModel>(0.25);
    std::printf("%.4f\n", apply_secret_markup(model->quote(100.0 + argc)));
    return 0;
}
```

`strings -n 8` on the linked executable, `-O2 -g0` and `-s` (stripped at link) in every row:

| Build | What `strings` found besides library names |
|---|---|
| GCC 16.2 and Clang 23.1, otherwise default | the exception message; the assertion text `price < 1e9 && "price out of range"`; the function signature `double apply_secret_markup(double)` (glibc's `assert` reports the function); the source path `/app/example.cpp`; the type names `N7pricing5ModelE` and `N7pricing11SpreadModelE` |
| GCC, `-ffile-prefix-map=/app/=` added | the same, with the path reduced to `example.cpp` |
| GCC, `-fno-rtti -DNDEBUG` added | the exception message only |

`nm` on the same GCC build without `-s` listed `apply_secret_markup(double)`, the class's member
functions and `typeinfo for pricing::SpreadModel`; with `-s`, "no symbols". `nm -D` still listed
the dynamic imports (`__assert_fail`, `operator new`, `std::invalid_argument`...), which the
loader needs and stripping does not remove.

What each item is and what controls it:

- **The static symbol table** names every function and global. `strip` (or `-s` at link) removes
  it. It is not needed at run time; keep it in the separate debug file, keyed by build ID.
- **The dynamic symbol table** lists what the binary exports and imports. It is needed at run
  time. For a shared library, `-fvisibility=hidden` with explicit exports keeps it to the
  intended interface; the GCC manual says this also improves link and load times and "produce[s]
  more optimized code" (`.claude/skills/cpp-build-tooling/references/warnings-hardening-sanitizers.md`).
- **RTTI names** (`N7pricing5ModelE` is the mangled `pricing::Model`) are data, not symbols:
  stripping does not remove them. `-fno-rtti` (GCC and Clang) or `/GR-` (MSVC; `/GR` is on by
  default) stops generating them for your polymorphic classes, at the price of `typeid` and of
  `dynamic_cast` to derived types; the GCC manual warns that mixing code compiled with and without
  RTTI "may not work". Type information for thrown types is still generated, so an exception
  class's name stays visible.
- **Assertion text and function names** come from `assert`. `NDEBUG` removes them, and with them
  the check, which is why `assert` is never the guard for input validation
  (`.claude/rules/cpp/error-handling.md`). The same applies to logging macros that embed
  `__FILE__`, `__func__` or `std::source_location`.
- **Source paths** (`__FILE__`, debug information) reveal the build machine's layout and user
  names. `-ffile-prefix-map=OLD=NEW` (GCC 8, Clang 10) rewrites them, and also makes the build
  reproducible (`supply-chain.md` section 4).
- **String literals** (error messages, format strings, SQL, URLs, internal host names) are
  always there. Assume every literal is public.
- **Debug information** (`-g`) is a complete map: types, variable names, line numbers. Ship
  without it; archive it.
- **The compiler command line**, when recorded (`-frecord-gcc-switches`, or the producer string
  of debug information), reveals flags and paths; decide which artefact carries it.
- **On Windows**, the linker writes the PDB's location into the image; `/PDBALTPATH:%_PDB%`
  records only the file name instead of the build machine's full path.

## 3. Rules

- **No secret in the binary.** Keys, passwords, tokens, internal URLs with credentials: read at
  run time from the environment or a secret store (`.claude/rules/cpp/security.md`). A secret that
  shipped is compromised: rotate it.
- **Strip release binaries, archive the debug data** by build ID
  (`.claude/skills/cpp-debugging/references/core-dumps-and-debug-info.md`).
- **Export only the interface** of shared libraries (`-fvisibility=hidden`, export macros).
- **Map build paths** with `-ffile-prefix-map`.
- **Consider `-fno-rtti` only where the code base does not need `dynamic_cast` or `typeid`**, and
  apply it to the whole program; it is a size and exposure decision, not a security boundary.
- **Do not rely on obfuscation, packing or anti-debugging checks.** They slow a reader down and
  cost you debuggability, crash analysis and sometimes the platform's own protections; they do
  not make a client-side check trustworthy.
- **Treat core dumps and memory snapshots like the binary plus its data**: they contain every
  secret the process held (`input-handling.md` section 7).

## 4. On a hot path

Stripping, `-ffile-prefix-map` and `NDEBUG` change no instruction on the hot path except the
removed assertions. `-fno-rtti` removes data, not code, for classes that never use `typeid` or
`dynamic_cast`. Hidden visibility is the one item that can change generated code, and the GCC
manual describes the change as an improvement; confirm on the binary
(`.claude/skills/cpp-compilers-codegen/SKILL.md`) rather than assume.

## 5. Checklist for a release artefact

- `nm` reports no symbols on the shipped executable; `nm -D` on a shared library lists only the
  intended API.
- `strings` on the artefact shows no build-machine path, no user name, no credential, no
  internal host name, no assertion text the team did not intend to ship.
- The debug file for the build ID is archived and matches (`readelf -n` on both).
- The binary checks of `compiler-linker-hardening.md` section 8 pass on the same artefact.

## Sources

- GCC 16.2 manual: "Options Controlling C++ Dialect" (`-fno-rtti`), "Options for Code Generation
  Conventions" (`-fvisibility`, `-frecord-gcc-switches`), "Options Controlling the Kind of
  Output" (`-ffile-prefix-map`); https://gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc/
- Linux man-pages: `strings(1)`, `strip(1)` (binutils).
- Microsoft Learn: `/GR (Enable Run-Time Type Information)`, `/PDBALTPATH (Use Alternate PDB
  Path)`.
- reproducible-builds.org: "Build path" (`-ffile-prefix-map` availability).
