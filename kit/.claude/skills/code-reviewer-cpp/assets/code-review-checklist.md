# C++ Code Review — Completion Checklist

Run through before calling a review done. Not every item applies to every codebase — check N/A
rather than skipping silently, so the report's coverage claim stays honest.

## Scope
- [ ] Target C++ standard confirmed from the actual build config, not assumed
- [ ] Build system, package manager, and CI setup identified
- [ ] Explicit statement of what was excluded from review (vendored code, generated code, build files)

## Mechanical pass
- [ ] `codebase-inventory.sh` run; largest files identified
- [ ] Raw `new`/`delete` density checked
- [ ] Most-included headers identified
- [ ] Hot-path construct counts read (where `std::function`, `shared_ptr`, node containers, mutexes and atomics concentrate)

## Tooling pass
- [ ] Compiler warnings maxed out and checked clean (or gaps noted as findings)
- [ ] clang-tidy run (or its absence noted as a finding)
- [ ] cppcheck run as a second opinion
- [ ] Sanitizer status of the test suite checked — ASan/UBSan at minimum, TSan when the code has threads (GCC and Clang; MSVC has ASan only)
- [ ] IWYU run if build-time hygiene is in scope

## Manual reading pass — ownership & lifetime
- [ ] Owning raw pointers checked
- [ ] `string_view`/`span`/reference lifetime checked at any boundary that returns or stores them
- [ ] Rule-of-0/3/5 compliance checked on classes owning a resource
- [ ] Move operations checked for `noexcept` where it matters for container use

## Manual reading pass — API, errors, concurrency
- [ ] Error-handling policy identified and checked for consistency across the reviewed scope
- [ ] Public API ownership semantics (borrow vs. own) checked for consistency
- [ ] Shared mutable state checked for consistent guarding
- [ ] Thread lifetimes checked for a join/cancellation/shutdown path

## Hot-path pass (`references/hot-path-review.md`; N/A if the repo declares no latency-critical path)
- [ ] The hot paths are named, with the evidence that makes them hot (budget, benchmark, annotation, or the user's answer)
- [ ] Allocation: no `std::string` building, container growth, `std::function`, `make_shared`, node-container update, `new` or `throw` per event; an allocation-count test exists or is requested
- [ ] Leaks and growth: ownership on every path, `shared_ptr` cycles, containers that only grow
- [ ] Locks: none held across I/O, logging, allocation or a callback; no lock or condition-variable wait on the hot thread without a stated reason
- [ ] False sharing: fields written by different threads are on different cache lines
- [ ] Every atomic ordering weaker than `seq_cst` has a stated reason; publication uses a release/acquire pair
- [ ] Lock-free code with dynamic nodes names its reclamation scheme (ABA and use-after-free considered)
- [ ] Lock order is consistent; two locks are taken together with `std::scoped_lock`
- [ ] No system call, logging, blocking call or first-touch page fault on the path
- [ ] Dispatch and branches in the inner loop checked (virtual, `std::function`, function pointers)
- [ ] Data layout: contiguous storage for what is iterated; hot and cold fields separated where the loop is measured
- [ ] Multi-socket deployment: thread pinning and first-touch placement asked about
- [ ] Latency evidence is percentiles (p50, p99, p99.9, p99.99, max) with the load model, not an average
- [ ] Each cost finding is worded as a hypothesis and carries its confirming command; each concurrency defect is a Blocker

## Architecture pass
- [ ] Dependency direction checked for inversions
- [ ] God Object/God Header candidates identified
- [ ] Extension-point design checked (interface+factory vs. scattered switch)
- [ ] Circular module dependencies checked, not just circular includes

## Modernization pass
- [ ] Every flagged dated idiom has a stated replacement, standard/library, and migration cost
- [ ] Objective upgrades and deliberate-choice suggestions kept visibly separate

## Report quality
- [ ] Every finding has location, mechanism, why-it-matters, fix, and effort; hot-path findings also have the `Confirm` line
- [ ] No finding states a speed-up without a measurement
- [ ] At least one Praise finding is present and meets the same evidence standard as a defect
- [ ] Quick wins and strategic work are separated and each links back to a specific finding
- [ ] Executive summary stands on its own without the rest of the report

## Verdict

- [ ] Ready to file
- [ ] Needs another pass — reason: ___________________________
