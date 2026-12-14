---
description: "Scan-only audit of a named Rust hot path against .claude/rules/rust/hot-path.md and the hot-path checklist of the rust-code-review skill: allocations, Arc clones, system calls and page faults, locks and blocking, async stalls and unbounded queues, memory orderings and ABA, false sharing, dispatch and bounds checks, data layout, unsafe added for speed, and how the tail is measured. Each finding gives the construct with file:line, why it costs, the tool and exact command that would prove it, and the fix. Changes nothing and runs no measurement: the commands are for the user. Use before optimizing, or to review a latency-critical path as it stands."
argument-hint: "<entry point: function, handler, module or crate> [--budget <target>]"
---

Arguments: $ARGUMENTS

Audit a hot path as it stands and report. This command changes nothing: no edits, no builds, no
profilers, no benchmarks. It reads code and build configuration and writes the commands that
would prove each suspicion. Git: none.

## 1. Name the path and why it is hot

- The entry point comes from the arguments: a function, a message handler, a module or a crate.
  None given: ask.
- Hot means a stated latency or throughput requirement, a benchmark, a marker in the repo, or a
  profile (`.claude/rules/rust/hot-path.md`). If nothing says so, ask once for the evidence and the
  budget (`--budget`, for example "p99.9 under 20 µs at 200k messages per second"). Without a
  budget the audit still runs; the report says that no finding can be ranked against a target.
- Note what decides the cost of a construct, from `Cargo.toml` and `.cargo/config.toml`: the
  edition and `rust-version`, the release profile (`opt-level`, `lto`, `codegen-units`, `panic`,
  `overflow-checks`), the `rustflags` and target CPU, the global allocator, the async runtime and
  its configuration. Across crates a non-generic function is a real call unless it is small,
  marked `#[inline]`, or the build uses LTO ("What the compiler and the build cost on a hot path"
  in `.claude/skills/rust-compiler-codegen-build/SKILL.md`; the profile keys in its
  `references/profiles-and-flags.md`).

## 2. Map the path

From the entry point, follow the calls with Grep and Read through decode, logic, state updates and
publication, and stop where work leaves the hot thread or task (a queue hand-off, another thread,
a spawned task). Write the path down as a short list with file:line, the thread or task that runs
each step (a dedicated thread, a Tokio worker, `spawn_blocking`), and what is shared with other
threads. Start-up code is out of scope except for what it must prepare: reserved capacity, pools,
pre-faulted and locked memory, thread placement, runtime sizes.

## 3. Check every step

Load `.claude/skills/rust-code-review/SKILL.md` and apply its "Hot-path checklist" to the whole
path rather than to a diff, with `.claude/rules/rust/hot-path.md` and the "Hot-path review checklist"
in `.claude/skills/advanced-rust-engineering/references/low-latency-and-tail.md`:

| Area | Look for | Detail |
|---|---|---|
| Allocation | `Box::new`, `format!`, `to_string`, `to_owned`, `to_vec`, `collect`, a `clone` of an owned buffer, `Vec` or `String` growth past its capacity, `Box<dyn ...>`, boxed futures and `#[async_trait]`, a `spawn` per message, serde into owned types | `.claude/skills/rust-memory-allocators/references/hidden-allocations.md`, `references/review-checklist.md` of the same skill |
| Sharing and contention | `Arc::clone` per message; a `Mutex`, `RwLock` or `Condvar` on the hot thread; a channel that parks; an atomic with no stated ordering argument; compare-exchange on an address or reused index without an ABA argument; counters of different writers on one cache line | `.claude/skills/rust-lock-free-concurrency/SKILL.md`, the "Review checklist" in its `references/verification.md`, and `references/false-sharing.md` |
| System calls and faults | `println!`, `eprintln!`, `dbg!`, a logger that writes on this thread, blocking `std::fs` or `std::net`, `thread::sleep`, `yield_now` in a loop, a large buffer first touched on the path | section 1 of `.claude/skills/rust-async-io-networking/references/measuring-and-review.md`; `.claude/skills/rust-memory-allocators/references/os-memory.md` |
| Async | a blocking call or long computation in a task, a guard across `.await`, a non-cancel-safe future in `select!`, an unbounded channel, large futures | section 3 of the same `measuring-and-review.md` |
| Cache and layout | pointer chasing, hot and cold fields mixed, a struct that grew, an array of structs where one field is read | `.claude/skills/rust-memory-allocators/references/layout-and-zero-copy.md` |
| Dispatch and bounds | `dyn Trait` or a boxed closure in an inner loop over a closed set of types; indexing that keeps a bounds check in the loop; `get_unchecked` without a measurement and a `// SAFETY:` proof | sections 3 and 4 of `.claude/skills/rust-compiler-codegen-build/references/codegen-control.md`; `.claude/skills/rust-unsafe-ffi-security/references/hot-path-and-review.md` |
| Hints and build | `#[inline(always)]`, `#[cold]`, `std::hint` calls, `target-cpu`, profile settings with no measurement behind them | section 4 of `.claude/skills/rust-compiler-codegen-build/references/measuring-and-review.md` |
| Tail measurement | how the path is measured today: percentiles, maximum, sample count, open or closed loop | `.claude/skills/rust-debugging-profiling-observability/references/latency-measurement.md` |

Also, where the path has them:

- sockets, event loops and wire decoding: section 4 of
  `.claude/skills/rust-async-io-networking/references/measuring-and-review.md`;
- broker, database or cache clients, serialisation: section 3 of
  `.claude/skills/rust-data-messaging/references/measuring-and-review.md`;
- logging, metrics and tracing: section 5 of
  `.claude/skills/rust-debugging-profiling-observability/references/playbook-and-review.md`;
- safety checks (bounds, overflow, validation): never propose removing one; the cost and the
  alternatives are in sections 1 and 2 of
  `.claude/skills/rust-unsafe-ffi-security/references/hot-path-and-review.md`.

## 4. Write each finding

- **Construct:** what it is, at file:line.
- **Why it costs:** which cost of `.claude/rules/rust/hot-path.md` it is (allocation, atomic on a
  shared line, system call, page fault, lock or `futex` wait, executor stall, cache or TLB miss,
  branch misprediction, indirect call, false sharing, copy) and the mechanism, as the skill
  states it. A number appears only with its source from the skill; otherwise none.
- **Prove it:** the tool, the exact command and what its output would show. The skills give
  these, for example:
  - allocations: a counting `#[global_allocator]` test around the path, expecting 0 after
    warm-up, run in release (`hidden-allocations.md`, "A test that fails when the hot path
    allocates"); `dhat` or heaptrack for where they come from;
  - system calls: `perf trace -s -p <pid>`; `strace -c -f -p <pid>` for counts only (it slows
    the process);
  - faults and switches: `perf stat -e page-faults,context-switches,cpu-migrations -p <pid>`;
  - cache and branches: `perf stat -e cycles,instructions,cache-misses,branch-misses -- <bench>`,
    `perf stat -d -- <bench>`;
  - false sharing and `Arc` counts: `perf c2c record -g -- <bench>`, then
    `perf c2c report --stdio`;
  - lock waits: a counting wrapper on the lock, and the `futex` line of `perf trace -s -p <pid>`;
  - executor stalls: Tokio's runtime metrics and poll-time histogram
    (`.claude/skills/rust-async-io-networking/references/tokio-runtime.md`, section 9);
  - bounds checks and dispatch: `cargo asm -p <crate> --lib <path>` on the release profile;
  - orderings and races: Miri with many seeds, loom for the protocol, ThreadSanitizer
    (`.claude/skills/rust-lock-free-concurrency/references/verification.md`).
- **Fix:** the change, in the repo's edition, and what it costs in clarity, safety or
  portability.
- **Priority:** the review skill's scale: a data race, a wrong ordering, ABA or a reachable
  deadlock is P0 without any measurement; an unmeasured allocation, system call, lock, blocking
  call, log or unbounded queue on the path is P1, written as a hypothesis; an unmeasured layout,
  dispatch, bounds-check or hint concern is P2.

`perf` needs access to the performance counters, and several commands attach to a process: the
user runs them, on the target machine, against a release build with symbols
(`.claude/skills/rust-debugging-profiling-observability/references/profiling.md`, section 1).
Never lower `perf_event_paranoid` or change any other machine setting.

## 5. Report

```markdown
## Hot-path audit: <entry point> (edition <YYYY>, rust <version>, profile <release settings>, budget: <target or none>)
Why it is hot: <the evidence>

### The path
1. `crates/feed/src/decode.rs:40` decode (thread: feed-rx) ...

| # | P | Construct | Location | Cost | Prove with |
|---|---|---|---|---|---|

### 1. [P1] <title>
`crates/feed/src/book.rs:88` · allocation
**Why it costs:** ...
**Prove it:** `<command>`; expect ...
**Fix:** ...
**Trade-off:** ...

### Measurement plan
<the few commands, in order, that rank these findings on the target: what each shows and which findings it settles>

### Not examined
<code outside the path, code that could not be read, build settings that could not be determined>
```

Offer next steps: `/rust-benchmark` when the path has no benchmark, `/rust-optimize` with a target
to change it. Add no line to `.claude/progress.log`.
