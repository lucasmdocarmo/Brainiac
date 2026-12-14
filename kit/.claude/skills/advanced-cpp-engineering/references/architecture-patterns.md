# Architecture Patterns, Boundaries & Physical Design (C++)

In an existing repo, its error strategy, layout and build system win
(`.claude/rules/cpp/error-handling.md`, `.claude/brainiac/BRAINIAC.md`); what follows is for new designs
and for reviews. CMake targets, presets and package managers in depth:
`.claude/skills/cpp-build-tooling/SKILL.md`. Test seams and fakes: `.claude/skills/cpp-testing/SKILL.md`.

## Logical architecture: clean/hexagonal in C++

The core rule (R. Martin's dependency rule: "source code dependencies can only point inwards";
A. Cockburn's ports and adapters is the same structure): **dependencies point inward, and inward
means "toward code with no I/O and no framework includes."** In C++ this is enforceable mechanically, not just by convention:

- Each ring is a separate static library with its own include directory; the domain library's
  CMake target lists zero third-party dependencies (no `target_link_libraries` entry for the
  domain target beyond the standard library; a missing include path or symbol then fails the
  build, which enforces what code review misses).
- Ports are abstract interfaces or concepts owned by the domain (`struct OrderRepository { virtual
  ~OrderRepository() = default; virtual std::expected<Order, Err> find(OrderId) = 0; };`, C++23
  for `std::expected`); adapters implement them at the edge.
- The domain uses domain types (`OrderId`, `Money`), never wire types (protobuf messages) or
  driver types (SQL rows). Mapping happens in adapters - this is the anti-corruption layer, and it
  is what keeps a proto schema change from rippling into business logic.
- Prefer **compile-time ports** (templates/concepts) when the adapter is chosen at build time -
  no dispatch at run time, and the calls can be inlined; use **runtime ports** (virtual) when substitution at runtime
  (tests with fakes count) is the requirement. Both keep the dependency arrow inward; pick per
  seam and say why.

## Enterprise patterns worth having in C++

| Pattern | C++ shape | Use when / why |
|---|---|---|
| Repository | Domain-owned interface; adapter wraps driver; returns domain values, not rows | Keeps persistence swappable and domain testable in memory |
| Unit of Work (the transaction boundary) | RAII transaction guard: `commit()` on the success path, rollback in the destructor on every other exit (`exception-safety.md`). Fowler's Unit of Work also keeps the list of objects changed in the transaction and writes them out together | A forgotten rollback cannot happen: the destructor does it |
| Transactional outbox | Same DB transaction writes state + outbox row; relay thread/process publishes, marks sent; consumers dedup by event id | State and event become atomic without a distributed transaction; a dual write to DB and broker loses or duplicates events under crash. The relay may publish a message more than once, so the consumer must be idempotent |
| Idempotent consumer | Dedup table keyed by message id, checked in the same transaction as the effect | At-least-once delivery is reality; this converts it to exactly-once effect |
| Anti-corruption layer | Mapping functions at the adapter; wire/legacy types never cross inward | Protects the domain model from other teams' schemas and legacy semantics |
| Strangler fig | New C++ module behind the same interface; router shifts traffic; old path deleted last | Migrating legacy code without a big-bang rewrite |
| Sidecar/ambassador | Separate process beside a C++ service: a sidecar extends it (telemetry, log shipping), an ambassador proxies its communication (TLS, retries) | Keeps cross-cutting infrastructure out of the binary, and the same helper serves services in any language |

## Error-handling strategy (a one-way door - decide once, write it down)

The strategies and where each wins:

1. **Exceptions**: broken invariants, constructor failures, cold paths. Cost model: no
   instructions executed on the non-throwing path with table-based unwinding (the tables cost
   binary size), but a throw is orders of magnitude slower than a return, and on older
   glibc/libgcc combinations the unwinder took a process-wide lock (glibc 2.35 added
   `_dl_find_object` so unwinders can avoid it) - never on hot paths, never as control flow,
   never across ABI/C boundaries; an exception that leaves a thread's entry function calls
   `std::terminate`. Details: `exception-safety.md`, `compiler-internals.md`.
2. **`std::expected<T, E>` (C++23) / status-code returns**: expected, recoverable failures -
   parse errors, not-found, timeouts. Composable (`and_then`), visible in signatures, predictable
   cost. The default for library and hot-path APIs.
3. **`std::optional<T>`**: absence that is not an error.
4. **Assert/terminate**: precondition violations in release-critical code where continuing is
   worse than dying (safety-critical, financial). Contracts are the design tool even without the
   contract syntax of the C++26 draft (`pre`, `post`, `contract_assert`; GCC 16 only so far):
   document preconditions at the interface.

Architectural rule: each layer declares its regime; translation happens at layer boundaries
(adapter catches driver exceptions, returns `expected` inward). Mixed ad hoc regimes leak
resources at seams and make every call site a guess. RAII is non-negotiable under every regime -
it is the error-handling architecture, the rest is signaling.

## API and ABI boundaries

- **API stability** is a promise about recompiling; **ABI stability** is a promise about *not*
  recompiling. Only make the second promise on purpose: every exported class layout, inline
  function, and template instantiation becomes frozen. Symptoms of accidental ABI contracts:
  crashes after upgrading a `.so` without rebuilding dependents.
- Techniques for a stable ABI edge when you need one: C API facade (Core Guidelines I.26: "If you
  want a cross-compiler ABI, use a C-style subset"),
  PIMPL (`unique_ptr<Impl>` - layout hidden, members addable), opaque handles, no inline functions
  or templates in the public surface, no STL types in signatures (their layout is not yours to
  promise). Version the namespace (`inline namespace v2`) to allow side-by-side.
- Plugin architectures: dlopen + C entry point returning an abstract interface pointer; both sides
  compiled with the same compiler family or communicating through C. Pin the interface version in
  the entry point; reject mismatches at load, not at crash.
- Wire contracts (proto files, REST schemas) are public API: additive evolution only, reserved
  field numbers, contract tests in CI.

## Physical design and build architecture

Physical design (J. Lakos, "Large-Scale C++", 2019) decides whether a large C++ code base stays
buildable:

- **Levelize**: components form a DAG; cycles between libraries are an architecture defect
  (fix by dependency inversion or by extracting the shared piece downward). `cmake --graphviz=`
  writes the target dependency graph; `include-what-you-use` reports includes that are missing or
  unused.
- **Header hygiene is build-time architecture**: forward declarations over includes, PIMPL on
  heavy dependencies, precompiled headers (`target_precompile_headers`, CMake 3.16) or modules for
  the stable prefix. Build time is a first-class force: state the budget and measure it.
- **C++20 modules** where toolchain maturity allows: real isolation (macros don't leak) and
  potentially faster builds (measure); CMake supports named modules from 3.28 with the Ninja
  generators and GCC 14, Clang 16 or MSVC toolset 14.34 or later; adopt at the library boundary
  first.
- **Dependencies**: pinned versions - a vcpkg manifest with a `builtin-baseline` (vcpkg has no
  lockfile) or a Conan lockfile; vendoring for supply-chain-critical or patched deps. Every third-party lib is a liability with a CVE feed - wrap it behind your own interface
  (adapter) so replacement is a file, not a migration.
- **One version rule**: a single version of each dependency in the binary; diamond version skew in
  C++ produces ODR violations - ill-formed with no diagnostic required, so silently undefined
  behaviour.
- CI gates as architecture enforcement: warnings-as-errors, clang-tidy profile, sanitizer jobs
  (ASan/UBSan always, TSan on concurrent targets), include-cycle check, an ABI comparison of
  each released `.so` against the previous one (`abidiff` from libabigail, or
  `abi-compliance-checker`).

## When to extract a service (the microservice bar for C++)

Extract a module into a network service only on a named force: independent scaling profile,
independent release cadence, team-ownership boundary, fault isolation, or a security boundary
(M. Fowler's description of microservices rests on the same properties: "independently
deployable", built around business capabilities; his "MonolithFirst" advises starting with a
monolith and peeling services off at the edges).
Extraction costs in C++ specifically: serialization on every call (the latency budget line),
version-skew handling, loss of LTO across the boundary, duplicated ops. A modular monolith of
static libraries with clean seams makes later extraction a refactor; premature extraction makes
every feature a distributed transaction.
