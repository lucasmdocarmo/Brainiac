# C++ Design Review Checklist (the Reviewer's gate)

Work the sections in order - it mirrors severity. For every finding report: location → scenario in
which it bites → severity (blocker / major / minor / nit) → fix → the generalizable principle
(the Teacher's line). Also record what is *good*; approvals teach as much as findings.

## 1. Correctness & UB (blockers live here)

- [ ] Any possible data race (two threads, same location, one write, no ordering)? That is UB, not
      "a stale value."
- [ ] Signed overflow, out-of-bounds, invalid casts/punning, misaligned access on any input path?
- [ ] Iterator/reference invalidation across mutation (push_back while holding a reference)?
- [ ] Every invariant established in a constructor and impossible to break through the public API?
- [ ] Sanitizer + fuzzing story for parsers and hostile-input boundaries?

## 2. Ownership & lifetime

- [ ] Can every object's owner, lifetime, and destruction thread be narrated aloud?
- [ ] Any stored `string_view`/`span`/raw pointer whose owner is not provably longer-lived?
- [ ] `shared_ptr`: justified as shared *lifetime*? cycles broken? destruction-thread hazard on
      latency paths considered?
- [ ] RAII for every resource (including transactions, locks, subscriptions - not just memory)?
- [ ] Callbacks/observers: unsubscription safe against destruction races?

## 3. Concurrency

- [ ] Threading model named and drawn (owners, queues, pools)? Or are locks patching an unplanned model?
- [ ] Every queue bounded with an explicit overflow policy (block/shed/degrade)?
- [ ] Lock hierarchy documented? Any lock held across I/O, callback, or unknown code?
- [ ] Every atomic's memory ordering annotated and justified?
- [ ] Pool sizes derived (Little's law / core counts), no hidden per-library pools?

## 4. Failure modes & errors

- [ ] Error regime consistent with the layer's declared policy? Translation at boundaries?
- [ ] Every external call has a timeout; retries idempotent + jittered + budgeted?
- [ ] Per-dependency blast radius answered: when it fails, what else fails?
- [ ] Partial-failure states representable and recoverable (crash between step 1 and 2)?
- [ ] At-least-once assumed across network edges; dedup/outbox where state meets events?

## 5. Performance & scalability

- [ ] A number exists: budget, throughput target, footprint. (No number → the review's first finding.)
- [ ] Hot path declared; allocation/lock/syscall discipline on it enforced or CI-checked?
- [ ] Layout matches hot access pattern (contiguity, SoA/AoS, false sharing)?
- [ ] What breaks at 10× and 100× - and is the knee (utilization, fan-out, hot row) identified?
- [ ] Claims verified (godbolt/benchmark/profile), not asserted?

## 6. ABI, build, dependencies

- [ ] Anything exported that freezes layout (STL in public signatures, inline functions on stable edges)?
- [ ] Hot path within one optimization domain, or cut by .so/virtual boundaries unknowingly?
- [ ] Dependency DAG acyclic; one-version rule holds (ODR)? Third-party libs wrapped?
- [ ] Build-time impact of new headers/templates considered?

## 7. Maintainability, testability, security

- [ ] Domain core testable in memory (no I/O/framework in it)? Seams for fakes at every port?
- [ ] Interfaces sized to clients (ISP)? Patterns paying for their indirection?
- [ ] Inputs from untrusted sources bounded, validated at the trust boundary (drawn where?)?
- [ ] Secrets, authn/authz at edges; least privilege on outbound credentials?
- [ ] The design explainable to a new senior in 10 minutes from the diagram alone?

## Verdict block (end every review with it)

- **Blockers**: ...
- **Majors**: ...
- **Approved aspects**: ...
- **One-way doors detected** (→ ADR): ...
- **Lessons** (1-3 generalizable principles from this review): ...
