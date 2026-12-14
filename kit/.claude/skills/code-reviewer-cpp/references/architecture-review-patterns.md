# Architecture Review Patterns

This pass steps back from lines to structure. Most of the code-smell catalog is verifiable by
reading a single file; architecture problems only show up by reading the relationships *between*
files, and they get more expensive to change the longer they stay, because more files come to
depend on the boundary that is wrong.

## What to look at

**Dependency direction.** Draw (mentally or literally) which modules `#include`/link against
which others. A "core" or "domain" module that includes a "UI" or "infra" module has its
dependency arrow backwards — the stable, high-value logic should not know its delivery mechanism
exists. Fix with an interface owned by the core module and implemented by the infra module
(dependency inversion), not by the core module reaching outward.

**Layering violations.** Confirm the codebase's own stated layers (if documented) are actually
respected — a "presentation" layer calling directly into a "data access" layer, skipping the
domain layer in between, is a layering violation even when each individual call looks harmless.

**Cohesion.** For any file or class, ask: do the things in here change for the same reason? A
class with methods that serve unrelated stakeholders (billing logic and audit logging in the same
class, say) will be edited for unrelated reasons by unrelated people, and every edit risks the
other concern.

**Circular dependencies at the module level**, not just the header level. Two static libraries
that need each other to link is a stronger signal than two headers that need each other to
compile — the latter can sometimes be a small oversight, the former means the module boundary was
drawn in the wrong place. CMake tolerates the cycle only between `STATIC` libraries (it repeats
the whole cycle on the link line), so the cycle can exist without any build error to point at it;
look for two targets that name each other in `target_link_libraries`.

**God Object / God Header.** Heuristics: a class with more public methods than a reviewer can
summarize in one sentence per responsibility; a header included by a large fraction of the
codebase and touched almost every sprint. Both indicate responsibility that should be split along
the seams of *why* each part changes.

**Extension-point design.** When the codebase needs to support a growing set of variants (file
formats, payment providers, message types), check whether that variation is expressed as an
abstract interface plus a factory/registry, or as an `if`/`switch` on a type enum scattered across
many files. The latter is "shotgun surgery": adding one new variant requires editing N unrelated
files instead of one, and it is very easy to miss one of the N. A `switch` over an
enumeration with no `default:` label at least gets a compiler warning for a missing enumerator
(`-Wswitch`, part of `-Wall` in GCC and Clang); a `default:` label silences it.

**ABI/API boundary review.** For any header that ships as a public interface (a library boundary,
a plugin API): does it leak implementation types into the interface? Does it pass standard
library types or its own templates across the boundary, which makes every client depend on an
ABI-compatible compiler, standard library and set of build options? (Two examples from the
vendors' documentation: libstdc++ has two ABIs for `std::string` and `std::list`, selected by
`_GLIBCXX_USE_CXX11_ABI`; MSVC binaries built with `/GL` or linked with `/LTCG` are compatible
only with exactly the same build tools.) Is the exported class
layout something the project has committed to keeping stable across versions, and does it actually
do so? These questions matter far more at a library boundary than inside a single application
binary, where they are usually non-issues.

**Build architecture.** Does the CMake (or equivalent) target structure mirror the logical module
graph, or is it one flat glob-everything target where the real dependency graph is invisible to
both tooling and reviewers? A build graph that matches the logical graph makes the dependencies
readable from the `target_link_libraries` calls instead of discoverable only by reading code.

**Error-handling strategy, at the architecture scale.** The code-smell catalog covers this
per-function; the architecture question is different: is the policy written down anywhere, and is
it actually uniform across every module that claims to follow it?

**Testability, at the module-boundary scale.** Can the domain/business logic be exercised in a
unit test without linking or standing up the real infrastructure (a real database, a real
network)? If not, the "functional core / imperative shell" pattern from the smell catalog needs to
be applied at the module boundary, not just inside individual functions.

**Threading and data ownership, at the architecture scale.** For a system with a latency budget,
the structural questions come before any line-level one: which thread owns each piece of mutable
state, where work crosses from one thread to another (a queue, a lock, an atomic), which of those
crossings are on the latency-critical path, and whether start-up work (allocation, loading,
warm-up) is separated from the steady state. A design in which the hot thread shares a lock with
logging, configuration reload or statistics has its worst-case latency tied to those other
activities. The line-level checks are in `hot-path-review.md`.

## Symptom → likely root cause → fix

| Symptom you hear from the team | Likely architectural root cause | Fix |
|---|---|---|
| "Every bugfix touches five or more files" | Responsibility scattered instead of encapsulated (shotgun surgery) | Consolidate the responsibility behind one interface |
| "We can't unit test without linking half the binary" | No dependency inversion at the module boundary | Introduce an abstract interface, inject the concrete implementation |
| "The build is slow; changing one header rebuilds everything" | Monolithic shared headers, no PImpl, no forward declarations | Build-architecture pass; PImpl and header splitting are in `code-smell-catalog.md` (sections 3 and 8), build-speed tooling in `.claude/skills/cpp-build-tooling/references/build-speed-and-modules.md` |
| "Adding a new type means editing a switch statement in eight places" | Missing polymorphism / open-closed violation | Virtual dispatch, `std::variant` + `std::visit` (C++17) for a closed set, or an explicit registration mechanism |
| "Latency is fine on average but has spikes we cannot explain" | The hot thread shares a lock, an allocator, a cache line or a core with unrelated work | Hot-path pass (`hot-path-review.md`): find the shared resource with the commands given there before changing the design |
| "Nobody understands how module A and module B are supposed to interact" | Undocumented or inconsistent boundary contract | Write the boundary down (an ADR-style note is enough), then make the code match it |

## Reporting architecture findings

Architecture findings still follow the standard finding format from `SKILL.md` — location becomes
a module or a small set of files rather than a single `file:line`, and the fix often has a real
migration cost worth stating explicitly (this is usually the "strategic work" side of the
quick-wins/strategic-work split in `review-report-format.md`, not a same-afternoon fix).
