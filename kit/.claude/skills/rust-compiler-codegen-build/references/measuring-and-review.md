# Validating a gain, and the review checklist

How to show that a build setting, a hint, a vector kernel or a layout change made the
program better, and what to check when reviewing such a change.

Checked on 2026-11-27. The `perf` options are from the `perf-stat(1)` and
`perf-annotate(1)` manual pages (man7.org) and were cross-checked against this kit's C++
edition; they were **not executed here**. Benchmark harnesses and the tail-latency method
are documented once in the kit and are referred to, not repeated:
`.claude/skills/advanced-rust-engineering/references/performance-tuning.md` (criterion,
`gungraun`, coordinated omission, HdrHistogram, CI gates) and
`.claude/skills/advanced-rust-engineering/references/low-latency-and-tail.md`.
`.claude/rules/rust/performance.md` is the rule this file serves: no claim without numbers.

## 1. Why compiler-level changes need more care than others

- **The effects are small and the noise is the same size.** A change of code layout moves
  a benchmark by a few percent in either direction for reasons unrelated to the change:
  alignment of a loop, which functions share a page. Two single runs prove nothing.
- **The effects are not local.** LTO, PGO, `codegen-units` and the target CPU change every
  function. A micro-benchmark of one function cannot see what happened to the rest.
- **The average hides the result.** A layout that makes the common path shorter and a rare
  path longer improves the mean and can worsen p99.99.
- **The artifact changes.** The binary that was tested is not the binary that ships unless
  the pipeline makes it so.

## 2. The procedure for one change

1. **Write down the hypothesis and its mechanism.** "Fat LTO will inline `Price::ticks` from
   the `types` crate into the matching loop" can be checked. "LTO makes it faster" cannot.
2. **Confirm the mechanism in the artifact** before timing anything: the call is gone from
   the loop (`cargo asm`), the loop uses `ymm` registers, the panic call site disappeared,
   the binary has the BOLT note. If the mechanism did not happen, stop: any timing
   difference is noise or an accident.
3. **Fix the measurement.** Same machine, pinned cores, fixed frequency, the same input,
   the profile and flags that ship. Build both variants from the same commit.
4. **Measure the counters.**

   ```bash
   perf stat -r 10 -e instructions,cycles,branches,branch-misses,L1-icache-load-misses,iTLB-load-misses \
       -- ./target/x86_64-unknown-linux-gnu/production/bench-replay --input day.capture
   perf stat -d -r 10 -- ./target/x86_64-unknown-linux-gnu/production/bench-replay --input day.capture
   perf stat --topdown -- ./target/x86_64-unknown-linux-gnu/production/bench-replay --input day.capture
   ```

   `-r <n>` repeats the command and prints the mean and the standard deviation; `-d` adds
   the L1 and last-level data-cache events (`-d -d` the TLB events); `--topdown` prints the
   top-down breakdown where the CPU supports it. `bench-replay` stands for a program that
   runs the workload a fixed number of times.

   What should move:

   | Change | Counter that should move |
   |---|---|
   | Inlining, LTO, bounds-check removal | Fewer instructions and fewer branches for the same work |
   | PGO, BOLT, `#[cold]`, layout | Fewer branch misses and taken branches, fewer instruction-cache and iTLB misses, a smaller front-end-bound share |
   | Vectorisation, wider target CPU | Fewer instructions per element; check cycles too, since wide instructions are not always cheaper per cycle |
   | `select_unpredictable` | Fewer branch misses on the search; more instructions is normal |

   If the time moved and the expected counter did not, suspect the measurement.
5. **Measure the tail** on the path that matters, with the open-loop method of the kit:
   p50, p99, p99.9, p99.99 and the maximum from a histogram, at the production rate, for a
   run long enough to contain the rare events. Compare distributions, not two numbers.
6. **Measure on a workload the change was not tuned on.** A PGO or BOLT gain that exists
   only on the training input is overfitting.
7. **Measure the costs**: build time (`cargo build --timings`), binary size
   (`cargo size`), peak memory of the link step for LTO.
8. **Decide and record.** Keep the change only if the counters and the tail agree with the
   hypothesis. Put the numbers, the hardware, the compiler version and the commands in the
   change description. A setting without a recorded measurement is a candidate for removal
   at the next compiler upgrade.

For micro-benchmarks of a kernel: criterion on a quiet machine, or an instruction-count
harness (`gungraun`, the successor of `iai-callgrind`) for a CI gate, both as described in
`performance-tuning.md`. Pass inputs and outputs through `std::hint::black_box`, and read
the benchmark's own assembly once: a benchmark whose loop was folded away measures nothing.

## 3. Seeing where the time is, at instruction level

```bash
perf record -g -- ./target/x86_64-unknown-linux-gnu/profiling/app --replay day.capture
perf annotate --stdio -s 'app::book::match_order'
```

`perf annotate -s <symbol>` shows the samples per instruction of one function, with source
lines when the binary has line tables (`debug = "line-tables-only"` or more; `-l` prints the
matching source lines). The symbol name here is an example. Requirements on the build:

- line tables, and symbols not stripped (`profiles-and-flags.md`, section 2.4);
- a way to walk the stack: frame pointers (`-C force-frame-pointers=yes`) or DWARF
  unwinding (`perf record --call-graph dwarf`);
- with lld, the link argument the flamegraph README asks for
  (`binary-size-and-linking.md`, section 5);
- a `perf` recent enough to demangle v0 symbol names
  (`pipeline-and-reading-output.md`, section 5).

The instruction a sample is attributed to can be off from the one that caused the event:
`perf-list(1)` documents this "skid" and the `:p`, `:pp` and `:ppp` event modifiers that
request more precise attribution. Read the neighbourhood of a hot instruction, not the
single line.

## 4. Review checklist

**Profile and flags**

- Is the change to `[profile.*]`, `RUSTFLAGS` or `.cargo/config.toml` a change of its own,
  with numbers? (`.claude/rules/rust/performance.md`)
- Does `panic = "abort"` match the failure model of the service?
- Are the flags in the repository, with no dependence on the caller's environment? Does a
  `RUSTFLAGS` in CI silently replace the config file's `rustflags`?
- Is the target CPU a named level that every production host satisfies? Is `native` absent
  from anything that ships?
- Do benchmark, profiling and shipping builds share the code-generation settings?
- Does the shipping build keep line tables and symbols somewhere retrievable?

**PGO and BOLT**

- Is the training workload described, stored and defensible as representative? Does it
  exercise the rare paths that must be fast?
- Is the profile recorded from the commit that is built? rustc stops on a missing profile
  file, not on a stale one.
- Were the test suite and the latency benchmark run on the final, rewritten binary?
- Is there a baseline build without the profile for bisecting regressions?

**Source-level control**

- Does every `#[inline(always)]`, `#[cold]`, `cold_path`, `select_unpredictable` and
  `assert_unchecked` have a measurement, and is it still true after this change?
- Is a new `get_unchecked` or `unsafe` call of a `#[target_feature]` function covered by a
  `// SAFETY:` comment that names where the proof is established, by Miri, and by a
  benchmark? Could a reslice, an assertion or an iterator do the same?
- For every `#[target_feature]` function: are all features it relies on listed and all of
  them detected? Is detection done once? Is there a scalar implementation, and a test that
  compares against it on awkward lengths?
- Is a `dyn` call in an inner loop intended? Is a generic function with many
  instantiations large?
- Does an `asm!` block declare every clobber, and are its `options` true?

**Build**

- Does every build script emit `rerun-if` lines, write only to `OUT_DIR`, read the target
  from the environment, and stay off the network?
- Are new features additive? Did the enabled feature set of a shared dependency change
  (`cargo tree -e features`)?
- Is the release build `--locked`, with the toolchain pinned?
- For a cross build: tuple, CPU, libc version and C compiler written down; tests run on the
  target architecture; benchmarks on real hardware.

## Sources

- `perf-stat(1)` (`-e`, `-r`, `-d`, `--topdown`), `perf-annotate(1)` (`-s`, `-l`,
  `--stdio`), `perf-list(1)` (event modifiers), man7.org.
- The files of this skill for every item of the checklist; the kit's
  `advanced-rust-engineering` references for the benchmark and tail-latency methods.
