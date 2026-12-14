# Domain 14 — Testing and Verification

Read this when designing a test strategy, and whenever unsafe or concurrent code is
delivered — those two carry mandatory verification obligations.

## The layers and what each catches

| Layer | Catches | Cost |
| --- | --- | --- |
| Unit tests | Logic on the paths you thought of | Cheap, fast |
| Property tests | Logic on the paths you did not | Cheap to write, seconds to run |
| Fuzzing | Panics, crashes, UB on adversarial input | Continuous, hours to value |
| Miri (nightly) | UB in unsafe on the paths the tests run: aliasing, provenance, alignment, uninit, data races | Much slower than native; small tests only |
| `loom` | Atomic ordering bugs across interleavings | Exponential in threads and operations; tiny models |
| Sanitizers (ASan/TSan, nightly) | Races and memory errors including FFI | Slower than native; measure on your suite |
| Model checking (Kani) | Proves or refutes a property within the harness's bounds, or runs out of resources | Setup cost, strongest guarantee |
| Deterministic simulation | Distributed-system failure sequences | High setup, very high value |
| Benchmarks with a gate | Performance regressions | Moderate |

The obligation rule: unsafe code ships with a Miri-runnable test; lock-free code ships
with a loom model; a parser ships with a fuzz target. These are not optional extras —
they are the evidence that the `SAFETY` comments are true. The everyday test rules
(where tests live, determinism, the commands) are in `.claude/rules/rust/testing.md`.

## Property testing

```rust
// Cargo.toml: [dev-dependencies] proptest = "1"
// Not compiled for this page: proptest is not on the Rust Playground. The macros and
// strategies were checked against the proptest 1.12.0 documentation on docs.rs.
// `Message`, `encode` and `decode` are the crate's own; `any::<Message>()` needs
// `Message: Arbitrary` (written by hand or derived with proptest-derive).
use proptest::prelude::*;

proptest! {
    #[test]
    fn encode_decode_roundtrip(msg in any::<Message>()) {
        let mut buf = Vec::new();
        encode(&msg, &mut buf);
        let back = decode(&buf).expect("decode of our own encoding must succeed");
        prop_assert_eq!(msg, back);
    }

    #[test]
    fn decode_never_panics(bytes in prop::collection::vec(any::<u8>(), 0..4096)) {
        // Arbitrary bytes may be rejected with `Err`. A panic is the bug this test looks for.
        let _ = decode(&bytes);
    }
}
```

The properties worth reaching for, in rough order of how often they find bugs:
round-trip (encode/decode, serialize/deserialize), invariant preservation (a data
structure's invariants hold after any operation sequence), equivalence to a simple
reference implementation, idempotence, and commutativity where claimed. Shrinking is the
feature that makes this pay — a failure arrives as the minimal counterexample, not a
4 KB blob.

## Fuzzing

`cargo fuzz` needs a nightly toolchain (it passes `-Z` flags for the sanitizer) and is
installed with `cargo install cargo-fuzz`, which writes outside the repository: the
user runs that.

```bash
cargo +nightly fuzz init                         # once per crate: creates fuzz/ with a first target
cargo +nightly fuzz add decode_target            # scaffolds fuzz/fuzz_targets/decode_target.rs
cargo +nightly fuzz run decode_target -- -max_total_time=3600   # libFuzzer option: stop after 3600 s
```

```rust
// fuzz/fuzz_targets/decode_target.rs
// Not compiled for this page: libfuzzer-sys is not on the Rust Playground. The shape is
// the template cargo-fuzz 0.13 generates, and `fuzz_target!` was checked against the
// libfuzzer-sys 0.4.13 documentation on docs.rs.
#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // The result is ignored on purpose: an `Err` for bad input is correct behavior.
    // The fuzzer reports panics and, through the sanitizer, memory errors.
    let _ = mycrate::decode(data);
});
```

Fuzz anything that parses untrusted input. `cargo fuzz run` builds with AddressSanitizer
by default (`--sanitizer address`; `leak`, `memory`, `thread` and `none` are the other
values), so memory errors in unsafe paths surface rather than silently passing. Keep
the corpus between runs so coverage accumulates instead of restarting from nothing.
`bolero` is a front end that runs one harness as a property test or under a fuzzing
engine (libFuzzer, honggfuzz), and has a Kani plugin (`bolero-kani`).

## Miri and loom in CI

```yaml
- run: cargo +nightly miri test -p core-datastructures        # scope it: Miri is slow, run it where unsafe lives
- run: RUSTFLAGS="--cfg loom" cargo test --release --test loom_models
```

Keep both scoped to the crates that need them. The number of interleavings loom explores
grows exponentially with threads and operations, and loom refuses a model with more
than `MAX_THREADS` threads (5 in loom 0.7, the main one included). If a model does not
finish, it is too large, not loom's fault — shrink it to the specific invariant under test, or bound the search
with `LOOM_MAX_PREEMPTIONS`. The code under test must use loom's types under
`#[cfg(loom)]` for the model to see its atomics.

## Deterministic simulation testing

For distributed code, the highest-value technique is to make the whole system
deterministic and drive it with a seeded pseudo-random schedule: abstract time, network,
and randomness behind traits; implement a simulated version that controls message
delivery order, injects partitions, delays, and node restarts; then run thousands of
seeds in CI. A failing seed reproduces exactly, which converts "it happened once in
production" into a deterministic test case.

```rust
// Everything nondeterministic goes through this trait, so that a simulation can
// replace all of it.
pub trait Env {
    // Simulated time advances only when the simulation says so.
    fn now(&self) -> Instant;
    fn sleep(&self, d: Duration) -> impl Future<Output = ()>;
    // The simulation may delay, reorder, drop or duplicate the message.
    fn send(&self, to: NodeId, msg: Message);
    // Seeded, so a failing run can be replayed exactly.
    fn rng(&mut self) -> &mut impl Rng;
}
```

(`-> impl Trait` in a trait method needs Rust 1.75 or later; `Rng` is the `rand` crate's
trait, and `NodeId` and `Message` are the system's own types.)

The discipline this imposes — no `Instant::now()`, no `tokio::time::sleep`, no direct
socket writes in domain code — is the same discipline that makes the code testable at
all. This is what `madsim` and `turmoil` provide off the shelf.

## Test organization in a workspace

```
crates/domain/
├── src/lib.rs                     # #[cfg(test)] mod tests: unit tests with access to private items
├── tests/                         # integration tests: public API only, one binary per file
│   └── roundtrip.rs
├── benches/                       # criterion benchmarks
fuzz/                              # created by cargo fuzz init; builds only on nightly
```

`cargo fuzz init` makes `fuzz/` a member of the existing workspace by default (add it to
`workspace.members`); `cargo fuzz init --fuzzing-workspace=true` gives it its own
`[workspace]` instead, which keeps the nightly-only build out of stable `--workspace`
commands (cargo-fuzz 0.13).

Doctests are the underrated layer: every example in the documentation of a library
target is compiled and run by `cargo test`, so documentation cannot drift from the code
(`cargo test --all-targets` and `cargo nextest run` skip them: see
`.claude/rules/rust/testing.md`). Use `?` in doctests
with a `# fn main() -> Result<(), Box<dyn Error>> {` hidden wrapper rather than
`unwrap()`, so the examples model good practice.

## Assertions worth writing that are not about logic

- `assert_eq!(size_of::<HotStruct>(), 64)` — layout regression guard; a field added to a
  hot struct that pushes it over a cache line is a silent performance bug.
- Allocation-count assertions on the hot path (see `low-latency-and-tail.md`).
- `assert!(size_of::<Result<T, E>>() <= 24)` — error-size guard; the bound is the budget
  you chose.
- Compile-fail tests with `trybuild` for API misuse that should not compile: typestate
  transitions, sealed traits, lifetime constraints. If a safety property is enforced by
  the type system, test that the type system actually rejects the violation.
