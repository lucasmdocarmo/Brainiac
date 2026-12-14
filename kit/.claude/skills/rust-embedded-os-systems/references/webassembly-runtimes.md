# WebAssembly runtimes as embedding targets, in outline

When a Rust service runs untrusted or third-party code (plug-ins, user scripts, strategy
modules) inside its own process, a WebAssembly runtime is the sandbox. This file covers
only what decides latency and determinism when embedding one. Checked on 2026-11-30
against docs.rs for wasmtime 51.0.0 (`Config`, `Engine`, `Module`,
`PoolingAllocationConfig`) and wasmer 7.5.0, the rustc platform-support page (1.100), the
Rust 1.100.0 release notes, the Inside Rust blog post "Sunsetting the rustwasm GitHub org"
(2025-07-21), the WebAssembly core specification and crates.io. No example is given: the
runtimes are not on the compile services, and the calls named were checked one by one on
docs.rs. Re-checked on 2026-12-07: wasmtime is at 51.0.1 (a patch release with the same
`Config` wording; 52.0.0 is in release candidates), wasmer at 7.6.0 (MSRV 1.99, same
compilers and headless mode), wasmi at 2.0.5.

## 1. Targets

| Target (Rust 1.100) | Tier | Use |
|---|---|---|
| `wasm32-unknown-unknown` | 2 | browsers and embedders that provide their own imports |
| `wasm32-wasip1`, `wasm32-wasip1-threads` | 2 | WASI preview 1 |
| `wasm32-wasip2` | 2 | WASI 0.2 components |
| `wasm32-wasip3` | 2 (promoted in Rust 1.100) | WASI 0.3 |

## 2. wasmtime 51.0.0

Bytecode Alliance; Apache-2.0 WITH LLVM-exception; MSRV 1.97. The `Config` options that
matter for a latency budget, as its documentation describes them:

- **Bounding guest run time.** `consume_fuel(true)` instruments the code to count work and
  traps when the fuel runs out; it is deterministic, and the documentation calls the
  instrumentation "somewhat expensive". `epoch_interruption(true)` instead checks a
  deadline against a counter the embedder advances with `Engine::increment_epoch` (for
  example from a timer thread): cheaper, not deterministic. Pick fuel when results must
  reproduce, epochs when only the bound matters.
- **Instantiation without system calls.** `allocation_strategy` with
  `InstanceAllocationStrategy::Pooling` preallocates instance slots: "there's no need to
  mmap ... a new region and configure it with guard pages", which "avoids whole-process
  virtual memory locks". With copy-on-write images and guard regions turned off and enough
  memory kept resident, "no virtual memory management is required at all in a steady
  state ... no virtual memory locks or IPIs need happen". Costs listed there: a very large
  virtual reservation, memory kept paged in between uses, and fixed maximum counts.
- **Bounds checks.** With a large `memory_reservation` (4 GiB for 32-bit memories) and a
  guard region (`memory_guard_size`), generated code relies on guard pages instead of
  explicit bounds checks; `signals_based_traps(false)` disables that, and the
  documentation says Wasm programs "have been measured to run up to 2x slower" then. The
  out-of-bounds trap arrives as a signal handled inside the process.
- **Compile ahead.** `Engine::precompile_module` produces bytes that
  `unsafe Module::deserialize` loads later without compiling; deserialising is `unsafe`
  because the bytes must come from a trusted precompile with a compatible engine.
  `cranelift_opt_level` and `parallel_compilation` change compile time.

Large reservations interact with process-wide memory locking: `mlockall(MCL_CURRENT)`
compares the whole address space with `RLIMIT_MEMLOCK` unless the process has
`CAP_IPC_LOCK` (`linux-threads-and-timers.md` section 4).

## 3. wasmer 7.5.0

MIT. Its documentation describes pluggable compilers: `wasmer-compiler-singlepass` ("a
fast compilation-time but an unoptimized runtime speed"), `wasmer-compiler-cranelift`
(balanced), `wasmer-compiler-llvm` (the most optimised code); a "headless" mode that runs
precompiled modules without a compiler; and cross-compilation of modules. Its performance
claims come without a method in that page: measure with your modules.

## 4. Interpreters and the toolchain

- `wasmi` 2.0.5 is an interpreter (no code generation), for environments where generating
  machine code is not allowed or a small runtime matters more than speed.
- The Rust and WebAssembly working group's GitHub organisation was archived (plan announced
  2025-07-21 for September 2025); `wasm-bindgen` (0.2.130) moved to a new `wasm-bindgen`
  organisation, and `wasm-pack` 0.15.1 lists `github.com/wasm-bindgen/wasm-pack` as its
  repository on crates.io. Templates and installers that point at `rustwasm.github.io` or
  `github.com/rustwasm` date from before that move.

## 5. What to measure

- The cost of a host-to-guest call and back, with the arguments the service really
  passes; copies into and out of linear memory are part of it.
- Instantiation time per request if instances are created per request (pooling or not).
- The tail with the interruption mechanism enabled, because fuel or epoch checks are in
  the guest's loops.
- Memory: reservations, resident memory kept by pooled slots, and the interaction with
  memory locking.
