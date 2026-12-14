---
name: rust-code-review
description: Reviewing a Rust change at principal level - the review contract (context first, findings only for what the change introduced, evidence for every finding, read-only, no git without the user's authorization), the P0 to P3 severity scale and the verdict rule, the finding format, what to check by area (soundness of every unsafe block, unsafe fn and unsafe impl Send or Sync, lifetimes and ownership, error handling and panics, concurrency and atomic orderings, async blocking, locks held across .await and cancellation, public API and semver, tests, dependencies and build scripts), and the hot-path checklist with the command that confirms each cost. Every check names the kit rule behind it and the kit skill that proves it; the verified Clippy lints and tools that help are in references/lints-and-tools.md. Use when reviewing a Rust diff, pull request, module or crate, when auditing unsafe code or a latency-critical path before merge, or when deciding how severe a Rust finding is.
---

# Rust code review

How to review a Rust change so that every finding is true, located, explained and ranked. This
page is the contract, the scale and the checklist; the mechanism behind each check, and the
proof, live in the kit skill the check names. Read that file before writing a finding of its
kind, and do not restate it in the report: cite it.

Checked on 2026-12-07 for Rust 1.100 (edition 2024). Every Clippy lint named here was found,
with the group given, in the Clippy lint list for `rust-1.100.0`; tool options were checked
against their manuals (`references/lints-and-tools.md` lists the sources). The page contains
no code to compile.

## The review contract

1. **Context before findings.** Read once: `edition` and `rust-version` in `Cargo.toml`, and
   `rust-toolchain.toml`; the lint configuration (`[lints]`, `[workspace.lints]`,
   `clippy.toml`, `rustfmt.toml`); whether the crate forbids `unsafe`; whether others depend on
   it (published, or used by other crates) or it is a binary; its error crates, async runtime
   and test runner; the repo's review rules (`AGENTS.md`, `CLAUDE.md`); which paths are
   declared hot (`.claude/rules/rust/hot-path.md`) and where input crosses a trust boundary. A fix
   uses only what the repo's edition and `rust-version` allow.
2. **Findings only for what the change introduced:** problems on added or modified lines, and
   existing code whose behaviour the change breaks (a caller that relied on a removed
   guarantee; an `unsafe` block whose invariant a safe edit elsewhere in the module no longer
   keeps). Older problems go under "Noticed outside the change", five lines at most, unranked.
3. **Shown, not suspected.** Each finding has a location, the mechanism (the causal chain and
   the rule it breaks), the scenario in which it bites in this code, and the fix. Re-check every
   P0 and P1 against the code: who calls it, with what, on which thread. What cannot be shown
   goes under "Questions"; the verdict does not count it.
4. **Defects need no measurement; costs do.** Unsoundness, a data race, a wrong ordering, a
   reachable panic or deadlock is a defect as read. A cost on a hot path is a hypothesis with a
   `Confirm` line: the test or the exact command whose output would prove it. No speed-up figure
   without a measurement (`.claude/rules/rust/performance.md`).
5. **Read-only.** Edit nothing, apply no fix, never `cargo fix` or `cargo clippy --fix`. Tool runs
   are optional help (`references/lints-and-tools.md`). `cargo clippy` compiles the change and so
   runs its build scripts and procedural macros on this machine (`.claude/rules/rust/security.md`):
   run it only on code the user trusts, and with `--locked` so that Cargo stops instead of
   rewriting `Cargo.lock`. A lint the repo set to `allow` is the repo's decision, not a finding.
6. **No git** unless the user authorized the read-only commands for this review
   (`.claude/brainiac/BRAINIAC.md`, "Git: never without explicit authorization"). Otherwise read
   the files, or ask for the file list or the diff text.
7. **No Rust fact from memory.** Confirm it in the skill named for the area, the standard
   library documentation or the Reference, or mark it "unverified". Say which edition and Rust
   version a finding assumes when it matters.
8. **Say what is good**, with the same evidence: a pattern to keep and copy. Layout belongs to
   rustfmt, not to the review.

## Severity and verdict

| P | Name | Meaning |
|---|---|---|
| **P0** | Blocker | Undefined behaviour that can execute: an `unsafe` block whose obligations do not hold; a safe public function or trait impl through which safe code can cause undefined behaviour (every caller can reach a public API); an `unsafe impl Send` or `Sync` that admits a data race. A data race, a wrong `Ordering`, ABA, a reachable deadlock or data loss. A panic, unbounded allocation or recursion that input can trigger in a library or a long-running service (foundation 2: a denial of service). A security defect of `.claude/rules/rust/security.md` on a path input reaches. A Miri or sanitizer report until it is shown to be false. A measured breach of a stated latency budget |
| **P1** | Major | The same defects where nothing reaches them yet (a private helper whose contract the next caller can break); in a command-line tool, a panic on bad input. An `unsafe` block without `// SAFETY:`, or an `unsafe fn` or `unsafe trait` without `# Safety` (foundation 1). New `unsafe` with no test that reaches it under Miri, and no stated reason and stand-in. An unintended semver break in a crate others depend on. New behaviour or a bug fix without a test. A queue or channel that load can fill without bound. On a declared hot path: a new allocation, system call, lock, blocking call or log statement that has not been measured |
| **P2** | Minor | A bounded maintainability cost: a dependency's type exposed in an error, a missing `#[must_use]`, a `clone` that quiets the borrow checker off the hot path, a comment that restates the code. On a hot path: an unmeasured layout, dispatch, bounds-check or hint concern |
| **P3** | Nit | Cosmetic or naming; one line, no debate |

- **Pick one level** and say what decided it. A condition ("P0 if this runs on the receive
  thread") is settled by reading the code; when it cannot be, the finding is a Question.
- **Verdict:** **block** when there is a P0; **fix before merge** when there is a P1; **approve
  with comments** with only P2 and P3; **approve** with none.

## Finding format

```markdown
### 1. [P1] <specific title>
`crates/feed/src/book.rs:123` · <area>
**Mechanism:** <why it fails: the causal chain, and the rule it breaks>
**Scenario:** <when it bites in this code: the input, the caller, the thread or the interleaving>
**Fix:** <the change, in the repo's edition; a short sketch when it helps>
**Confirm:** <for costs and suspected undefined behaviour: the test, Miri or loom run, or command>
```

## What to check, by area

Work down the areas in this order; never lead with style while soundness is at risk.

**1. `unsafe` and soundness.** Rules: foundation 1 of `.claude/brainiac/rust.md`;
`.claude/rules/rust/security.md`, "`unsafe` and FFI". Proof: the checklist in section 4 of
`.claude/skills/rust-unsafe-ffi-security/references/hot-path-and-review.md`, for every block the
change adds and every block whose surroundings it changes.

- Necessity: a safe form overlooked (`split_at_mut`, `get_disjoint_mut`, `spare_capacity_mut`,
  `zerocopy` or `bytemuck`); `unsafe` to quiet the borrow checker; `unsafe` for speed without a
  measurement.
- One operation per block, its `// SAFETY:` covering every obligation in that operation's
  `# Safety` documentation; invariants written at the fields. Privacy is the boundary: every
  writer in the module is part of the proof, so read the whole module, not only the diff.
- Soundness of the safe API: can a panicking closure, a wrong `Ord`, `Hash` or `Clone`, a leak
  or a re-entrant call make it cause undefined behaviour
  (`.claude/skills/rust-unsafe-ffi-security/references/drop-variance-panic-safety.md`)?
- Validity and aliasing: no reference to uninitialised, misaligned or aliased memory
  (`&raw const`, `&raw mut` instead); `set_len` only over written elements; `transmute` with
  both types written and no lifetime change; provenance kept
  (`.claude/skills/rust-unsafe-ffi-security/references/aliasing-and-provenance.md`).
- `unsafe impl Send` or `Sync`: the comment states the access protocol; `T: Send` when values
  move to another thread, `T: Sync` when two threads hold `&T`; automatic impls that are too
  permissive (an `AtomicPtr<T>` field is `Send + Sync` for every `T`)
  (`.claude/skills/rust-lock-free-concurrency/references/memory-model-and-atomics.md`, "Stating
  `Send` and `Sync` for your own type").
- Edition 2024: `unsafe extern` blocks, `#[unsafe(no_mangle)]`, no references to `static mut`,
  `std::env::set_var` is `unsafe`, and rustc's `unsafe_op_in_unsafe_fn` warns
  (`.claude/skills/rust-unsafe-ffi-security/references/unsafe-contract.md`, section 6).
- FFI: the ABI string, panics caught at `extern "C"` exports (an escaping panic aborts since
  Rust 1.81), every value from C checked, memory freed by the allocator that made it
  (`.claude/skills/rust-unsafe-ffi-security/references/ffi.md`).
- Evidence: a test that reaches the block under Miri with Stacked and Tree Borrows; for FFI and
  system calls Miri cannot run, the sanitizer job that covers them
  (`.claude/skills/rust-debugging-profiling-observability/references/ub-detection.md`).

**2. Lifetimes and ownership.** Rules: `.claude/rules/rust/coding-style.md`, "Visibility and
signatures". Proof: `.claude/skills/rust-idioms/references/ownership.md` (borrow-checker errors
by code), `.claude/skills/advanced-rust-engineering/references/ownership-and-lifetimes.md`.

- A `clone`, `'static` bound, `Arc<Mutex<_>>`, `Rc<RefCell<_>>` or `unsafe` added to make a
  borrow error go away: the ownership question is still open.
- Parameters take `&str`, `&[T]`, `&Path` (Clippy `ptr_arg`, style); owned only when kept.
- Leaks safe Rust allows: `Rc` or `Arc` cycles without `Weak`, `mem::forget`, `Box::leak`,
  `into_raw` without `from_raw` on every path, a task or thread nobody stops, a map or cache
  with no bound or removal (`.claude/skills/rust-memory-allocators/references/review-checklist.md`).
- Drop order: a lock guard that lives longer than needed, or in a `match` scrutinee; edition
  2024's shorter temporary scopes in `if let` and tail expressions.

**3. Errors and panics.** Rules: foundation 2; `.claude/rules/rust/error-handling.md`. Proof:
`.claude/skills/rust-idioms/references/error-handling.md`; panics and overflow as denial of
service in section 3 of `.claude/skills/rust-unsafe-ffi-security/references/security-hardening.md`.

- `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, slice indexing, a narrowing `as` or
  arithmetic that can overflow on a path input reaches. Overflow panics in a debug build and
  wraps in release by default: sizes and offsets from input use `checked_*` and `try_from`.
- A failure dropped: `let _ =` on a `Result` without a comment, `.ok()` that discards an error.
- Library error types: `Error`, `Display`, `Debug`, `Send + Sync + 'static`; no `anyhow::Error`
  and no dependency's type in the public API by accident; the cause in `source()` or in the
  message, not both; no decision by message text; logged or returned, not both.
- A panic in `Drop`; a panic that can reach `extern "C"`; a thread panic or a poisoned `Mutex`
  handled on purpose; `process::exit` in a library.
- Public functions document `# Errors` and `# Panics` (BRAINIAC.md, "Comments and documentation").

**4. Concurrency and orderings.** Rules: `.claude/rules/rust/performance.md`, "Concurrency";
`.claude/rules/rust/hot-path.md`. Proof: the "Review checklist" of
`.claude/skills/rust-lock-free-concurrency/references/verification.md`, for every atomic the
change adds or touches; `references/locks.md` of the same skill.

- Every `Relaxed` has a reason, every `Acquire` and `Release` names its partner, every `SeqCst`
  names the two variables it relates. x86-64 proves nothing about orderings.
- `compare_exchange_weak` only in a loop; the failure ordering chosen by what is done with the
  `Err` value; ABA on any address or reused index; who frees a node, and when.
- Non-atomic data read while another thread may write it is a data race, even if the value is
  discarded; pointers in `AtomicPtr`, never `AtomicUsize`.
- Locks: short sections with no I/O, allocation, logging, callback or `.await` inside; one lock
  order; poisoning decided; `Condvar::wait` in a loop on a condition.
- Fields written by different threads on different cache lines; shared state where one owner
  and messages would do.
- Evidence for a new lock-free structure: a loom model that was run (with its bound), Miri with
  many seeds, ThreadSanitizer (which does not understand `fence`), a stress test on the
  weakest-ordered hardware deployed to. Missing evidence is P1.

**5. Async.** Rules: `.claude/rules/rust/performance.md` (no blocking, no guard across `.await`);
`.claude/rules/rust/hot-path.md` (bounded queues). Proof: section 3 of
`.claude/skills/rust-async-io-networking/references/measuring-and-review.md`; sections 5, 7, 8
and 10 of `.claude/skills/rust-async-io-networking/references/tokio-runtime.md` and section 5 of
`.claude/skills/rust-async-io-networking/references/async-internals.md`.

- A blocking call in a task (`std::fs`, `std::net`, `thread::sleep`, a synchronous client,
  `block_on`), or a long computation that never yields.
- A `std` or `parking_lot` guard alive across `.await` (Clippy `await_holding_lock`, suspicious);
  a `RefCell` borrow across `.await` (`await_holding_refcell_ref`, suspicious).
- Cancellation: a future that is not cancel-safe (`read_exact`, `write_all`, a multi-step
  future) as a `select!` branch or under `timeout`; state changed before an `.await` and
  restored after it; a dropped `JoinHandle` (the task detaches); a future never polled
  (`let_underscore_future`, suspicious).
- An unbounded channel, a spawn per message without a limit, an outbound call without a
  deadline, a retry loop without a bound; large values alive across `.await` (`large_futures`,
  pedantic); a shutdown with no deadline.

**6. Public API and semver.** Rules: `.claude/rules/rust/coding-style.md`;
`.claude/rules/rust/error-handling.md`, "Error types". Proof: "API design", "Feature flags" and
"Semver discipline" in `.claude/skills/advanced-rust-engineering/references/architecture-and-workspaces.md`,
and the Cargo book's SemVer chapter. Decide first whether anyone outside the workspace depends
on the crate, and say so.

- Major changes in the Cargo SemVer chapter: a public item removed, renamed or moved; a field
  added to a struct whose fields are all public; a variant added to an enum without
  `#[non_exhaustive]`; a trait item without a default; a bound tightened; a parameter added or
  removed; a `repr` change it lists; a Cargo feature removed; `std` required where `no_std` was
  supported. Raising `rust-version` and adding inherent items are "possibly breaking".
- A type that stops being `Send`, `Sync` or `Unpin` (a new `Rc`, raw-pointer or `Cell` field)
  breaks callers; cargo-semver-checks reports it as major (`auto_trait_impl_removed`).
- A returned `impl Trait` captures every lifetime in scope in edition 2024; capturing more
  generic parameters is a major change.
- Smallest visibility, private fields, honest derives, `#[must_use]`, `#[non_exhaustive]` on
  types that may grow, conversions named by cost; features additive.
- New public items have doc comments, and their examples compile as doc tests.

**7. Tests.** Rules: `.claude/rules/rust/testing.md`. Proof:
`.claude/skills/rust-idioms/references/testing.md`,
`.claude/skills/advanced-rust-engineering/references/testing-and-verification.md`.

- New behaviour has a test; a fix has one that fails without it; every `Err` variant, empty
  input, boundary and one past it.
- Deterministic: no real time, network, environment variables or sleeps;
  `#[should_panic(expected = "...")]`.
- Property tests or fuzz targets for parsers of untrusted input; a `compile_fail` doc test or
  `trybuild` where an API must not compile (a type that must not be `Send`).
- `--all-targets` and cargo-nextest skip doc tests; a test deleted, `#[ignore]`d or loosened to
  get green is a finding.

**8. Dependencies, features and build scripts.** Rules: foundation 5;
`.claude/rules/rust/security.md`, "Dependencies"; `.claude/rules/rust/performance.md`, "`unsafe` and build
settings". Proof: sections 1 to 3 of
`.claude/skills/rust-unsafe-ffi-security/references/supply-chain-and-verification.md`; section 4
of `.claude/skills/rust-compiler-codegen-build/references/measuring-and-review.md`.

- A new crate: needed, licence, last release, advisories; version in `[workspace.dependencies]`
  in a workspace; a git dependency pinned to a revision; `Cargo.lock` changes beyond what it
  needs (an update as a side effect).
- `build.rs` and procedural macros run code at build time: `rerun-if` lines, writes only to
  `OUT_DIR`, the target read from `CARGO_CFG_*`, no network.
- Changed as a side effect: `[profile.*]`, `rustflags`, `target-cpu`, `panic`,
  `overflow-checks`, a lint level lowered, `#[allow]` where `#[expect(..., reason = "...")]`
  fits, `unsafe_code = "forbid"` removed, the edition, `rust-version`, `#![feature]`.

**9. Security, where the change crosses a trust boundary.** `.claude/rules/rust/security.md` line by
line on those lines: validation into a type at entry, size and nesting limits before allocating
or deserializing, checked arithmetic, `Command::arg` per argument, bound query parameters,
confined paths, no secret in `Debug`, logs or errors, constant-time comparison. For depth,
`/rust-security-review`.

## Hot-path checklist

Only for a path the repo declares hot (`.claude/rules/rust/hot-path.md`). A data race, wrong
ordering, ABA or reachable deadlock is P0 without measurement; a measured budget breach is P0;
the rest are hypotheses at the level shown until measured. Background and sourced figures:
"What costs time on a hot path" and "Hot-path review checklist" in
`.claude/skills/advanced-rust-engineering/references/low-latency-and-tail.md`.

| Construct in the diff | Cost | Confirm with | P | Proof |
|---|---|---|---|---|
| `Box::new`, `format!`, `to_string`, `to_owned`, `to_vec`, `collect`, `clone` of an owned buffer, growth past capacity, `Box<dyn ...>`, a boxed future, `spawn` per message | Allocation | A counting `#[global_allocator]` test, zero after warm-up, in release; `dhat` or heaptrack for where | P1 | `.claude/skills/rust-memory-allocators/references/hidden-allocations.md` |
| `Arc::clone` and drop per message | Atomic read-modify-write on a shared line | `perf c2c record`, then `perf c2c report --stdio` | P1 | `.claude/skills/rust-lock-free-concurrency/references/false-sharing.md` |
| `println!`, `eprintln!`, `dbg!`, a logger that writes, `std::fs`, blocking `std::net`, `thread::sleep` | System call | `perf trace -s -p <pid>`; `strace -c -f -p <pid>` for counts only | P1 | section 1 of `.claude/skills/rust-async-io-networking/references/measuring-and-review.md` |
| `Mutex`, `RwLock` or `Condvar` on the hot thread; a channel that parks | Lock wait, `futex`, wake-up | A counting wrapper on the lock; `perf trace -s -p <pid>` for `futex`; off-CPU stacks | P1 | "Measuring contention" in `.claude/skills/rust-lock-free-concurrency/references/locks.md` |
| A blocking call or long loop in a task; a guard across `.await` | Executor stall | Tokio runtime metrics, poll-time histogram; tokio-console in a diagnostic build | P1 | section 9 of `.claude/skills/rust-async-io-networking/references/tokio-runtime.md` |
| An unbounded queue or channel | Memory and latency grow under overload | Queue-depth metric in a soak run at the production rate | P1 | `.claude/skills/rust-data-messaging/references/off-the-hot-thread.md` |
| A large buffer first touched on the path | Page faults | `perf stat -e page-faults,minor-faults,major-faults -p <pid>` | P1 | `.claude/skills/rust-memory-allocators/references/os-memory.md` |
| Counters or atomics of different writer threads in one struct | False sharing | `perf c2c` HITM lines at different offsets | P2 | `.claude/skills/rust-lock-free-concurrency/references/false-sharing.md` |
| A hot struct that grew; array of structs where one field is read | Cache misses | `perf stat -d`; a `size_of` assertion | P2 | `.claude/skills/rust-memory-allocators/references/layout-and-zero-copy.md` |
| `dyn Trait` or a boxed closure in an inner loop over a closed set of types | Indirect call, no inlining | `cargo asm`; `perf annotate` | P2 | section 4 of `.claude/skills/rust-compiler-codegen-build/references/codegen-control.md` |
| Indexing in a hot loop | Bounds check that blocks vectorisation | `cargo asm`: `panic_bounds_check` in the loop | P2 | section 3 of the same file |
| `get_unchecked`, `unwrap_unchecked`, `assert_unchecked` added for speed | A panic traded for undefined behaviour | Soundness first (area 1), then the benchmark that justified it | P1 without both | `.claude/skills/rust-unsafe-ffi-security/references/hot-path-and-review.md` |
| `#[inline(always)]`, `#[cold]`, `std::hint`, `target-cpu`, a profile change | Unmeasured hint or build change | Before and after numbers on the target, same build otherwise | P2 | `.claude/skills/rust-compiler-codegen-build/SKILL.md` |
| A replaced `HashMap` hasher on keys an attacker can choose | HashDoS exposure | Who chooses the keys | P1 | `.claude/rules/rust/performance.md` |
| A claim of "faster", a mean, a closed-loop load | No evidence | p50, p99, p99.9, p99.99, maximum and sample count, open-loop | P2 | `.claude/skills/rust-debugging-profiling-observability/references/latency-measurement.md` |

## Report

Scope line (crates, files, lines added and removed, edition, `rust-version`), base, hot paths
with their evidence or "none declared", trust boundaries or "none". Then a table of findings
(number, P, title, location), the findings in order of priority, "Tests and checks" (what the
change's tests cover, what was run and what was not), Questions, "Noticed outside the change",
"Good in this change", and the verdict. The commands `/rust-review`, `/rust-security-review` and
`/rust-hot-path-audit` give the full template.

## Related skills

- `.claude/skills/rust-idioms/SKILL.md`: the idiomatic form a fix should take, by Rust version.
- `.claude/skills/advanced-rust-engineering/SKILL.md`: the reasoning behind design-level
  findings; `.claude/skills/rust-design-patterns-std/SKILL.md` for whether a pattern fits.
- `.claude/skills/rust-unsafe-ffi-security/SKILL.md`, `.claude/skills/rust-lock-free-concurrency/SKILL.md`,
  `.claude/skills/rust-memory-allocators/SKILL.md`, `.claude/skills/rust-async-io-networking/SKILL.md`:
  the proofs behind areas 1, 4, 5 and the allocation rows.
- `.claude/skills/rust-debugging-profiling-observability/SKILL.md`: the tools behind every
  `Confirm` line; `.claude/skills/rust-compiler-codegen-build/SKILL.md` for generated code,
  profiles and build scripts; `.claude/skills/rust-data-messaging/SKILL.md` for clients,
  serialisation and queues; `.claude/skills/rust-embedded-os-systems/SKILL.md` for `no_std`,
  interrupts and host settings.
