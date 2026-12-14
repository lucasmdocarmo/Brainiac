# Clean-code rules that survive performance work, and the ones that conflict

Most clean-code advice costs nothing at run time: names, small interfaces, `const`, tests. A few
rules, applied mechanically to a hot path, take away exactly what the compiler and the processor
need: visible callees, predictable branches, contiguous data. This file says which is which, why,
and what to do instead, with the generated code as evidence. The kit's performance rules are in
`.claude/rules/cpp/performance.md` and `.claude/rules/cpp/hot-path.md`.

## Contents

1. What the "premature optimisation" quote actually says
2. Rules that survive
3. Rules that conflict, and the resolution
4. Measured: one virtual call per element against data grouped by kind
5. Review questions
6. Sources

## 1. What the "premature optimisation" quote actually says

The sentence about premature optimisation comes from Donald Knuth, "Structured Programming with go
to Statements", *Computing Surveys* 6(4), December 1974, page 268. In the paper it is followed
directly by the other half of the argument: do not give up the opportunities in the critical 3
percent, look carefully at the critical code once it has been identified, and identify it with
measurement tools, because programmers' guesses about where the time goes fail. Quoting only the
first half turns a rule about *where* to optimise into a rule against optimising.

The Core Guidelines say the same in two parts: do not optimise without reason, prematurely, or
where it is not critical (Per.1 to Per.3), but "Design to enable optimization" (Per.7). The
practical split for a latency-critical system:

- **Decided early, with performance in mind, because they are expensive to change later**: data
  layout of the hot structures, the threading model and the hand-offs, the error strategy of the hot
  path, where the module and ABI boundaries are, and which interfaces are crossed per message.
- **Decided late, after a profile**: everything inside a function once its interface and data are
  right (loop shape, branch hints, intrinsics, manual inlining).

## 2. Rules that survive

| Rule | Cost on a hot path | Note |
|---|---|---|
| intention-revealing names, small and cohesive interfaces | none | |
| `const` by default (Con.1 to Con.5) | none | |
| RAII for every resource | the clean-up that had to run anyway | guards and destructors inline like any other code (`patterns.md`, section 6) |
| strong types instead of primitives | none, as long as the wrapper stays trivially copyable | measured in `values-and-interfaces.md`, section 2 |
| value semantics, contiguous containers | usually a gain | Per.16 "Use compact data structures", Per.19 "Access memory predictably" |
| one owner per resource, ownership in the signature | none | `std::shared_ptr` copies are the exception: an atomic update each (`.claude/rules/cpp/hot-path.md`) |
| tests, characterisation tests, sanitizer runs | none in the shipped binary | |
| generic code instead of copy and paste | none at run time; compile time and code size | each instantiation is code (`.claude/skills/cpp-templates-generic-programming/SKILL.md`) |
| no trivial getters and setters (C.131) | none | a plain `struct` for data without invariants also helps section 3's layout rule |

## 3. Rules that conflict, and the resolution

**"Functions should be small"** (*Clean C++*, chapter 4, which recommends four or five lines and at
most twelve to fifteen, following Robert C. Martin). Small functions cost nothing when the compiler
inlines them: GCC enables `-finline-small-functions` and `-finline-functions` at `-O2` (GCC manual,
Optimize Options), and MSVC's `/O2` includes `/Ob2`, inlining of any suitable function (Microsoft
Learn, `/O1, /O2`); Clang inlined the small callees of this skill's examples at `-O2`. They cost a real
call, and more important the optimisations that inlining enables (constant propagation,
vectorisation, removal of redundant loads), when the callee is not visible:

- defined in another translation unit, without LTO;
- called through `virtual`, a function pointer or `std::function`;
- exported from a shared library: calls through the PLT, and without
  `-fno-semantic-interposition` GCC does not inline or propagate across symbols that could be
  interposed (GCC manual);
- too large for the inliner's budget once everything else is inlined into it.

Resolution: keep functions small and keep the hot ones visible (in a header, in the same
translation unit, or with LTO); check the assembly of the hot function for `call`; use
`[[gnu::always_inline]]` or `[[gnu::flatten]]` only with a measurement (the GCC manual makes a
failed `always_inline` an error, and forcing inlining can grow code past the instruction cache).

**"Replace conditional with polymorphism"** (Fowler's refactoring catalogue). Right for behaviour
that varies per object at a coarse level; on a per-element path it turns a branch the predictor
handles into an indirect call the compiler cannot inline or vectorise through. Section 4 measures
it. Resolution: polymorphism at the boundary (one virtual call per batch, per session, per
strategy), and inside the loop a `std::variant` with a `switch`, a template, or data grouped by
kind so that each loop handles one kind (`patterns.md`, section 2).

**"Encapsulate state in objects"** applied as one heap object per entity, each with all its fields.
A loop that reads one field of every object then drags every other field through the cache, plus a
pointer chase per object. Resolution: for hot, numerous entities, separate the fields that the hot
loop reads (structure of arrays, or a hot and a cold struct), and keep encapsulation at the level of
the collection, not of each element (`.claude/skills/cpp-computer-architecture/SKILL.md`).

**"Don't repeat yourself"** when the shared helper serves both a hot and a cold caller and grows
branches, options or allocation for the cold one. Resolution: a hot path specialised for its case
and a general cold path, both tested against each other (a differential test,
`refactoring-legacy.md`, section 1). Duplication that is tested is cheaper than a branch on every
message.

**Layers of abstraction for their own sake** (a wrapper per library, an interface per class):
each layer can add an indirection (Per.13, "Eliminate redundant indirections"). Resolution: an
abstraction must pay for itself with a substitution that actually happens; otherwise use the
concrete type (`values-and-interfaces.md`, section 3).

**Exceptions for every error** (E.2) on a path where failures are frequent and expected: a throw
allocates and has no time bound. Resolution: error values on the hot path, exceptions elsewhere
(`error-strategy.md`).

**Immutability everywhere**: a new container per change allocates and copies. Resolution:
pure interfaces, in-place implementation, move instead of copy (`functional-techniques.md`,
section 1).

**Logging and metrics "everywhere it might help"**: a log call that formats and writes is a system
call on the hot path. Resolution: counters in memory and a logger that only copies arguments on the
hot thread (`.claude/rules/cpp/hot-path.md`, `.claude/skills/cpp-profiling-observability/SKILL.md`).

## 4. Measured: one virtual call per element against data grouped by kind

The same exposure sum written as a vector of polymorphic objects and as one array per field,
grouped by instrument kind:

```cpp
// C++20
#include <cassert>
#include <cstdint>
#include <memory>
#include <span>
#include <vector>

// ---- A: one object per position, behaviour behind a virtual function ----
class Position {
public:
    virtual ~Position() = default;
    virtual std::int64_t exposure() const = 0;
};
class Equity final : public Position {
public:
    Equity(std::int64_t q, std::int64_t p) : qty_(q), price_(p) {}
    std::int64_t exposure() const override { return qty_ * price_; }
private:
    std::int64_t qty_, price_;
};
class Future final : public Position {
public:
    Future(std::int64_t q, std::int64_t p, std::int64_t m) : qty_(q), price_(p), mult_(m) {}
    std::int64_t exposure() const override { return qty_ * price_ * mult_; }
private:
    std::int64_t qty_, price_, mult_;
};

// Per element: load a pointer, load the vtable, indirect call; objects may be anywhere in memory.
std::int64_t total_oo(std::span<const std::unique_ptr<Position>> book) {
    std::int64_t sum = 0;
    for (const auto& p : book) sum += p->exposure();
    return sum;
}

// ---- B: the same data grouped by kind, one array per field ----
struct EquityColumns { std::vector<std::int32_t> qty, price; };
struct FutureColumns { std::vector<std::int32_t> qty, price, mult; };

// Per element: contiguous loads and arithmetic; no call, so the compiler may vectorise.
std::int64_t total_columns(const EquityColumns& e, const FutureColumns& f) {
    std::int64_t sum = 0;
    for (std::size_t i = 0; i < e.qty.size(); ++i) sum += std::int64_t{e.qty[i]} * e.price[i];
    for (std::size_t i = 0; i < f.qty.size(); ++i) sum += std::int64_t{f.qty[i]} * f.price[i] * f.mult[i];
    return sum;
}

int main() {
    std::vector<std::unique_ptr<Position>> book;
    EquityColumns eq;
    FutureColumns fut;
    for (std::int32_t i = 1; i <= 1000; ++i) {
        book.push_back(std::make_unique<Equity>(i, 100));
        eq.qty.push_back(i);
        eq.price.push_back(100);
        book.push_back(std::make_unique<Future>(i, 50, 10));
        fut.qty.push_back(i);
        fut.price.push_back(50);
        fut.mult.push_back(10);
    }
    assert(total_oo(book) == total_columns(eq, fut));
}
```

What the compilers made of it at `-O2` (`/O2` for MSVC):

| | GCC 16.2 | Clang 23.1 | MSVC 19.51 |
|---|---|---|---|
| `total_oo`, per element | loads the pointer, the vtable and the slot, compares it with `Future::exposure` and `Equity::exposure` (speculative devirtualisation, both classes being visible), inlines the match, else calls through the register | indirect `call` | indirect `call` |
| `total_columns` | scalar loop, no call | scalar loop, no call | vectorised |

And what each element costs in memory, from the types: in A, an 8-byte pointer in the vector plus a
separately allocated object of 24 bytes (`Equity`: vtable pointer and two fields) or 32 bytes
(`Future`); in B, 8 bytes per equity and 12 per future, contiguous. Whether that is faster on a given
machine, and by how much, is a measurement: `perf stat -d` for the cache behaviour and a benchmark
for the time (`.claude/skills/cpp-profiling-observability/SKILL.md`). The layout makes
vectorisation possible; it does not make it certain, as the GCC and Clang rows show.

Two honest caveats. Version A is easier to extend with a new kind of position; version B makes
adding a kind a change in every loop. Choose B for the few hot loops over many elements, and keep A
(or a `std::variant`) where the set is open or the loop is cold.

## 5. Review questions

- Which design decisions in this change are expensive to reverse (layout, threading, error
  strategy, boundaries), and were they taken with the latency budget in mind?
- On the hot path: is every small function visible to the optimiser, and does the assembly show it
  inlined?
- Is there a virtual call, `std::function` call or function-pointer call per element where the set
  of behaviours is closed?
- Does the hot loop read one field from objects that carry many others?
- Did a "don't repeat yourself" refactoring add branches or options to the hot path for the sake of a
  cold caller?
- Is every claim that a change is faster or slower backed by a measurement on the target?

## 6. Sources

Checked on 2026-11-30:

- Donald E. Knuth, "Structured Programming with go to Statements", *Computing Surveys* 6(4),
  December 1974, pp. 261 to 301; the passage is on page 268 (read from a scan of the paper; the ACM
  page itself refused automated access).
- C++ Core Guidelines: Per.1 to Per.3, Per.7, Per.13, Per.16, Per.19, C.131, Con.1 to Con.5, E.2.
- GCC manual: Optimize Options (`-finline-small-functions` and `-finline-functions` at `-O2`,
  `-fsemantic-interposition`); Common Function Attributes (`always_inline`, `flatten`).
- Microsoft Learn: `/O1, /O2 (Minimize Size, Maximize Speed)` (`/O2` includes `/Ob2`).
- Martin Fowler's refactoring catalogue: "Replace Conditional with Polymorphism".
- The example was compiled with warnings as errors on GCC 16.2, Clang 23.1 (libstdc++ and libc++)
  and MSVC 19.51, and run, also under AddressSanitizer and UndefinedBehaviorSanitizer; the assembly
  was read on Compiler Explorer.
- Books consulted for topics: *Clean C++* (chapters 3 and 4), *Clean Code in C++* (chapter 9),
  *Software Architecture with C++* (chapter 11). Errors found in them are listed in the kit's review
  log for this skill.
