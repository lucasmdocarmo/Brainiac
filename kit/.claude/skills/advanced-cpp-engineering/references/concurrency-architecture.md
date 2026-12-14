# Concurrency Architecture and Parallelism (C++)

Concurrency is designed at the system level - which threads exist, what each owns, how data
crosses - not at the mutex level. A data race is UB (not "a stale read": the compiler assumes it
cannot happen and optimizes accordingly), so the architecture's first job is to make races
structurally impossible, and only then to make the residue fast.

For the implementation layer beneath this file - `memory_order` semantics, SPSC/MPMC ring
internals, hazard pointers, EBR, seqlocks, ABA - read `concurrency-memory-model.md`. This file
decides *which* structure exists; that one builds it correctly. Thread, lock and future idioms per
standard are in `.claude/skills/cpp-modern-idioms/SKILL.md`. No timing figure is quoted here: costs
are in `cpp-hot-path-semantics.md`, with their sources.

## Table of contents

1. The threading-model decision
2. Crossing boundaries: queues and hand-off
3. Backpressure and overload
4. Atomics and lock-free at the architecture level
5. Parallelism: data, task, and pipeline
6. Amdahl, Gustafson, and grain size
7. SIMD and GPU offload
8. Determinism and reproducibility
9. Coroutines and async
10. Review checklist

---

## 1. The threading-model decision (make it explicit, draw it)

Name the model in every concurrent design; each has a known bug-and-performance profile:

1. **Share-nothing sharding** (default for throughput): N workers, data partitioned by key
   (hash/range); each thread owns its shard outright - no locks inside a shard; cross-shard work
   goes through queues or is restructured away. Scales with the number of shards until the load
   is skewed; the answer to skew is repartitioning, not locks.
2. **Pipeline**: stages connected by queues (SPSC where possible); each stage single-threaded and
   trivially reasoned about; throughput = slowest stage; latency = sum of stage + queue times.
   Fits stream processing, codecs, market-data paths. Because the slowest stage sets the
   throughput, balance the stages (split or parallelize the slow one); a stage much faster than
   its neighbour spends its core waiting.
3. **Actor / message passing**: state confined to an actor, interaction only via mailboxes.
   Removes shared-state bugs by construction; costs message latency and requires backpressure
   design. Fits control planes, session management, distributed-ish in-process designs.
4. **Leader/followers or thread-per-core**: cores own everything (net queue, data, timers); no
   cross-core sharing on the fast path. Seastar is the reference C++ implementation: it "runs one
   application thread per core, and depends on explicit message passing, not shared memory
   between threads".
5. **Shared-state + locks**: the fallback for genuinely shared mutable data. Contain it: few,
   coarse, well-named locks; a written **lock hierarchy** (locks acquired only in a documented
   global order - deadlock becomes structurally impossible); measure contention before refining.
6. **Task parallelism on a pool**: decompose into independent tasks on a fixed-size executor.
   Never one-thread-per-request at scale; pool size ≈ cores for CPU-bound work. For tasks that
   also block, a task that waits W for every C it computes occupies a core for C/(W+C) of the
   time, so cores × (1 + W/C) threads keep the cores busy - a starting point to verify under
   load, not a law. One process-wide pool instead of one per library: several pools sized for
   the whole machine oversubscribe it, and the cost shows up in the tail.

## 2. Crossing boundaries: queues and hand-off

- SPSC ring buffer: the cheapest correct hand-off (two atomics, acquire/release, no locks); the
  pipeline workhorse.
- MPSC: multiple producers, single consumer-owner - the actor mailbox; still keeps consumer-side
  logic single-threaded.
- MPMC: reach for a vetted implementation; hand-rolled lock-free MPMC (ABA, reclamation) is a
  research project, not a sprint task.
- **Bounded queues only.** An unbounded queue converts overload into an OOM with a delay fuse.
  Boundedness forces the backpressure decision (below) at design time.
- Evaluate the lock-free hand-off before proposing a mutex-protected queue; if a mutex is the
  right answer, say why the lock-free alternative was rejected (contention level measured,
  complexity budget, reclamation cost).

## 3. Backpressure and overload (the part most designs omit)

When producers outpace consumers, the design must choose - explicitly - one of: **block** the
producer (natural throttling; fine in-process, dangerous at the edge), **shed** load (drop with a
metric; correct for real-time data where stale = worthless), **degrade** (cheaper code path), or
**buffer with a bound and an admission policy**. Little's law sizes the buffer: L = λW - a queue
of 10k items at 1k/s service is 10 s of latency hiding in the architecture. Review question for
every queue: "what happens when it fills, and who decided that?"

CoDel-style thinking beats depth limits at the edge: shed by *time in queue*, not queue length, so
overload becomes bounded latency instead of a backlog of stale work.

## 4. Atomics and lock-free: the architecture-level rules

- Lock-free is a *latency-tail and progress-guarantee* tool, not a throughput default; a
  well-shaped sharded design with occasional short mutexes usually wins on both simplicity and
  speed. Earn lock-free with a measured lock convoy or a hard progress requirement.
- Where used: annotate every atomic with its memory ordering and the reason (release-store to
  publish, acquire-load to consume, relaxed for counters with no dependent reads, seq_cst only for
  genuinely global ordering). An unjustified default-seq_cst in a hot loop and an unjustified
  relaxed publish are both review findings.
- Contended atomics serialize on the cache line (each update waits for the line to move between
  cores, and the cost climbs with core count):
  architecture answers are *reduce sharing* (per-thread counters aggregated on read, sharded
  stats) rather than *faster sharing*.
- TSan on every concurrent target in CI; stress tests with thread counts > core counts; for the
  crown jewels (a hand-rolled queue), model-check or exhaustively interleave with a tool.

## 5. Parallelism: data, task, and pipeline

- **Data parallelism first**: `std::for_each(std::execution::par_unseq, ...)` (C++17 parallel
  algorithms; libstdc++ from GCC 10 uses TBB when `<tbb/tbb.h>` is found, and then needs `-ltbb`,
  but without TBB it selects a serial backend and runs `par` on the calling thread - measured on
  GCC 10.1 and 16.2, and GCC 9.1 does not compile `<execution>` at all without TBB; libc++ 23 does
  not define `__cpp_lib_parallel_algorithm` - check the macro, and check that the work really
  spreads), TBB `parallel_for`, OpenMP - partition, compute, reduce. The
  callable passed with `par` must not race; with `par_unseq` it must also not call a library
  function that synchronizes with another call, such as taking a lock (allocation is exempt in the
  standard, [algorithms.parallel.exec] in C++17, but is a cost to keep out of the loop).
  - oneTBB: `tbb::parallel_for(tbb::blocked_range<int>(0,N), [&](const auto& r){...})`;
    `tbb::parallel_reduce` for reduction; `tbb::task_arena` for NUMA isolation;
    `tbb::flow::graph` for pipeline DAGs with back-pressure.
  - OpenMP: `#pragma omp parallel for schedule(dynamic, chunk)`; `reduction(+:sum)` for safe
    parallel reduction; classify every variable as `firstprivate` vs `private` vs `shared`.
  - Fork-join: `std::async(std::launch::async, f)` runs `f` as if on a new thread (an
    implementation may reuse threads); `std::future::get()` blocks, and so does the destructor of
    a future returned by `std::async`; avoid fine-grained `async` calls - the cost of starting a
    thread exceeds the benefit for small tasks.
- **Reductions**: thread-local partials merged once - never atomic accumulation in the loop.
- **Pipeline parallelism**: each stage on a dedicated thread, SPSC queues between; bounded queues
  define the backpressure policy at design time rather than discovering it at runtime.

## 6. Amdahl, Gustafson, and grain size

- Speedup S = 1 / (1 - p + p/n) where p = parallelizable fraction, n = cores.
- At p = 0.95, n = 64: S = 15.4×, not 64×. A 5% serial fraction caps speedup at 20× regardless of
  cores - identify and shrink the serial fraction (often the merge step or the allocator) before
  adding hardware.
- Gustafson's Law (weak scaling): S = n - (1 - p)(n - 1) - as problem size grows with core count,
  efficiency holds; relevant to HPC throughput, not to latency.
- Grain size: a task must be much larger than the cost of scheduling it; a million 100 ns tasks
  is scheduler benchmarking, not parallelism.

## 7. SIMD and GPU offload

- Vectorization prerequisites: a trip count computable before the loop starts (not necessarily a
  constant), no possible aliasing (`__restrict__`, a GCC/Clang extension), no calls the compiler
  cannot inline or vectorize, simple control flow. `#pragma GCC ivdep` / `#pragma clang loop vectorize(enable)` to hint
  when aliasing cannot be proven. Verify with `-fopt-info-vec` / `-Rpass=loop-vectorize`.
- Reduction patterns: horizontal sum of a `__m256` - add the upper 128-bit half to the lower
  (`_mm256_extractf128_ps`, `_mm256_castps256_ps128`, `_mm_add_ps`), then fold the four lanes with
  `_mm_movehl_ps` / `_mm_shuffle_ps` and `_mm_add_ps` / `_mm_add_ss`. Do it once after the loop,
  not per iteration.
- Scatter/gather (`_mm512_i32gather_epi32`) costs far more than a contiguous vector load;
  restructure data (SoA) instead when throughput matters. SIMD readiness is a *layout* decision made at design time.
- CUDA: `__global__` kernel, block/grid hierarchy, `cudaMalloc`/`cudaMemcpy` (synchronous),
  streams to overlap compute and transfer. A host-to-device copy has a fixed cost per call plus a
  per-byte cost; use `cudaMallocHost` (page-locked host memory) for staging buffers.
- When NOT to use a GPU: latency-dominated work (transfer cost exceeds compute savings) or low
  occupancy (the fixed cost of launching a kernel is not amortized). Measure both fixed costs on
  the target; they are on the order of microseconds.

## 8. Determinism and reproducibility

Required by replay-based testing, simulation, distributed consensus (state machines must be
deterministic), and financial audit:

- Inject the clock and the RNG (seeded, owned per component) - `Clock&` and `Rng&` are
  constructor parameters, never globals.
- Fixed iteration orders (no address-ordered containers in decision paths - `unordered_map`
  iteration order is unspecified, differs between standard libraries, and differs between runs
  when keys are addresses or the hash is seeded).
- Single-writer logs with sequence numbers make concurrent execution *replayable* even when
  scheduling is not deterministic.
- Floating point: reduction order changes results; fixed-order or Kahan summation where
  reproducibility is contractual. Note that `-ffast-math` trades exactly this for vectorization.

## 9. Coroutines and async (C++20)

Coroutines are a *notation* for async state machines, not a concurrency model; they still need an
executor and a cancellation story. Architecture guidance: adopt via a mature runtime/library
rather than hand-rolled promise types; keep coroutine code on clearly-owned executors; beware
lifetime bugs of lambdas/references captured across suspension points (the async version of
dangling views). Structured concurrency (nurseries/scopes - tasks cannot outlive their scope) is
the design discipline to demand, whatever the library.

## 10. Review checklist (concurrency)

- Which threading model, and is it drawn? Who owns each datum, and in which thread does it die?
- Every queue bounded, with a named overflow policy? Backpressure path traced end to end?
- Lock hierarchy written down? Any lock held across I/O or a callback (convoy/deadlock feed)?
- Every atomic ordering annotated and justified? TSan in CI?
- Pool sizes derived from a model (not "8 seemed fine")? Any hidden per-library pools?
- Serial fraction identified before adding cores? Grain size above scheduling overhead?
- Determinism requirements identified, clock/RNG injected?
