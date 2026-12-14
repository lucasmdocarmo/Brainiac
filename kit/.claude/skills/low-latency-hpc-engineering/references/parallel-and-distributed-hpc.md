# Parallel and Distributed HPC

Scaling from one core to a machine, and from one node to a cluster. The failure modes change at each
boundary and so do the tools.

What was checked, on 2026-11-26: the OpenMP example was compiled and run with `-fopenmp` on GCC
16.2 and Clang 23.1 (Compiler Explorer). Compiler Explorer offers no MPI library (`<mpi.h>` is not
found), so the MPI example was compiled only against a declaration-only stub of the MPI 4.1
bindings it uses; it was not linked or run. MPI signatures and thread levels are from the MPI 4.1
standard (MPI 5.0 was approved on 5 June 2025; the calls used here are unchanged since MPI 3.0).
Tool names and options were checked against each tool's own documentation. No timing or speed-up
figure is given: measure on the target system and compare with its own micro-benchmarks.

## Contents

1. Scaling models: Amdahl, Gustafson, USL
2. Shared-memory parallelism: OpenMP, TBB, rayon
3. Load imbalance: the quiet killer
4. MPI essentials for performance
5. Collectives and where their time goes
6. MPI + X: hybrid programming
7. RDMA, libfabric, UCX
8. Interconnects and topology
9. Parallel I/O
10. Fault tolerance and checkpointing
11. Diagnosing a distributed performance problem

---

## 1. Scaling models

Never extrapolate measured points with a ruler. Fit a model; the model names the limit.

```
AMDAHL (strong scaling: fixed problem, more workers)
    S(N) = 1 / (s + (1-s)/N)          s = serial fraction
    s = 0.05  ⇒  max speedup 20x, no matter how many nodes.
    Use to answer: "is there any point in going past N?"

GUSTAFSON (weak scaling: problem grows with workers)
    S(N) = s + (1-s)·N
    The honest model for most HPC: you buy nodes to run a bigger problem, not the same one faster.
    Report weak-scaling efficiency: T(1 unit on 1 node) / T(N units on N nodes).

UNIVERSAL SCALABILITY LAW (the one that predicts retrograde scaling)
    X(N) = λN / (1 + σ(N-1) + κN(N-1))
        σ = contention (serialization, queueing for a shared resource)
        κ = coherency (crosstalk: every worker must agree with every other — O(N²))
    κ > 0 means throughput PEAKS at N* = sqrt((1-σ)/κ) and then DECLINES.
    This is what actually happens to lock-heavy servers and to chatty all-to-all jobs.
```

Fit all three with `scripts/scaling_analysis.py` from a handful of measured points; it reports σ, κ,
the predicted peak concurrency, and the efficiency curve. A team that knows `N* = 34` stops
provisioning 64.

## 2. Shared-memory parallelism

| Framework | Model | Notes |
|---|---|---|
| **OpenMP** | Directive-based fork-join, plus tasks | The HPC default. Thread affinity is controlled by `OMP_PROC_BIND`/`OMP_PLACES`; set them, because threads that may move lose their NUMA placement |
| **oneTBB** (oneAPI Threading Building Blocks) | Task-based work stealing | Suits irregular and nested parallelism |
| **C++ standard parallelism** | C++17 parallel algorithms (`std::execution::par`, `par_unseq`) | Portable. The sender/receiver model (`std::execution`) is in the C++26 draft and no standard library ships it yet; the stdexec library is its reference implementation |
| **rayon** (Rust) | Work-stealing data parallelism over iterators | `par_iter()` in place of `iter()`; data races are rejected at compile time by `Send`/`Sync` bounds |
| **Threads + explicit partitioning** | Manual | The right answer for pinned, thread-per-core, latency-critical designs |

```bash
# The OpenMP settings that matter more than any pragma
export OMP_NUM_THREADS=32
export OMP_PROC_BIND=close      # threads stay near the primary thread; "spread" distributes them
                                # over the places (bandwidth-bound work across sockets)
export OMP_PLACES=cores         # one place per core; also: threads, sockets, or an explicit list
export OMP_WAIT_POLICY=active   # waiting threads keep spinning (lower wake-up latency, burns CPU);
                                # "passive" lets them sleep
```

Values as documented for GCC's libgomp, which follows the OpenMP specification: `OMP_PROC_BIND`
takes `true`, `false`, or a comma-separated list of `primary`, `close` and `spread` (one per
nesting level; `master` is the deprecated spelling of `primary` since OpenMP 5.1). libgomp also
accepts `ll_caches` and `numa_domains` for `OMP_PLACES`.

```cpp
// C++20; build with -fopenmp on GCC and Clang.
#include <cstddef>
#include <iterator>
#include <span>

// Sum of squares over a large array.
[[nodiscard]] double sum_squares(std::span<const double> values) {
    double total = 0.0;
    const std::ptrdiff_t count = std::ssize(values);
    // schedule(static): one contiguous block per thread, the same split as a first-touch
    // loop with the same schedule, so each thread reads pages placed on its own NUMA node.
    // reduction(+ : total): each thread adds into a private copy; the copies are combined
    // once at the end, so no cache line is written by two threads inside the loop.
    #pragma omp parallel for schedule(static) reduction(+ : total)
    for (std::ptrdiff_t i = 0; i < count; ++i) {
        const double value = values[static_cast<std::size_t>(i)];
        total += value * value;
    }
    return total;
}
```

The reduction changes the order of the floating-point additions, so the result can differ from the
serial sum in the last bits and between thread counts. Without `-fopenmp` the pragma is ignored
(GCC 16.2 reports it under `-Wall`; Clang 23.1 does not) and the loop runs serially.

```rust
use rayon::prelude::*;

pub fn kernel(c: &mut [f64]) { for x in c { *x *= 2.0; } }

pub fn run(data: &mut [f64]) {
    // rayon: chunk size matters as much as the parallelism
    data.par_chunks_mut(4096).for_each(kernel);
    // too-small chunks: scheduling overhead dominates; too-large: imbalance at the tail
}
```

The recurring shared-memory failure: **parallelizing a bandwidth-bound loop**. Threads scale until
the memory controllers saturate and then stop; adding more makes it slower through coherence and
queueing. Check the roofline before parallelizing (`scripts/roofline.py`).

## 3. Load imbalance

At scale, the job takes as long as the slowest rank. Imbalance appears in profiles as *collective
time* and is therefore routinely misdiagnosed as a network problem.

```
   rank 0  [====compute====][wait at barrier........]
   rank 1  [==compute==][wait......................]
   rank 2  [==========compute==========][wait......]
   rank 3  [================compute================]   ← the real cost
                                        ^ everyone's "MPI_Allreduce time" is this rank's lateness
```

Detect: compare per-rank compute time (not communication time) across ranks; mpiP and Score-P report
this directly. A quick proxy is to instrument the time *before* each collective on each rank.

Causes and fixes: uneven domain decomposition (use a space-filling curve or a graph partitioner -
METIS/ParMETIS, Zoltan); data-dependent work per element (dynamic scheduling, work stealing, or
over-decomposition with N_tasks ≫ N_ranks); heterogeneous hardware (weight the partition); and one
slow node (see stragglers, §11).

## 4. MPI essentials for performance

The four communication styles, by the calls that define them:

- **Blocking point-to-point** (`MPI_Send`, `MPI_Recv`): simple, and each call waits.
- **Non-blocking** (`MPI_Isend`, `MPI_Irecv`, `MPI_Waitall`): post early, wait late, compute in
  between. The default choice; the example below shows it.
- **Persistent requests** (`MPI_Send_init`, `MPI_Recv_init`, `MPI_Start`, `MPI_Wait`): set a
  communication pattern up once and restart it every time step.
- **One-sided, RMA** (`MPI_Win_create`, `MPI_Put`, `MPI_Get`, `MPI_Win_flush`): read and write
  a window of another rank's memory; this maps onto RDMA hardware.

```cpp
// C++20, MPI C bindings (signatures as in MPI 4.1).
#include <mpi.h>

#include <array>
#include <cstddef>
#include <span>

// One-dimensional halo exchange. u.front() and u.back() are ghost cells; the cells next to
// them are owned by this rank. `left` and `right` are neighbour ranks, or MPI_PROC_NULL at a
// domain boundary (communication with MPI_PROC_NULL completes at once and transfers nothing).
// `interior` is the work that does not read the ghost cells: it runs while the messages are
// in flight, which is the overlap that justifies non-blocking calls.
// Returns MPI_SUCCESS or the first error code. With the default error handler
// (MPI_ERRORS_ARE_FATAL) an error aborts the job instead of returning.
template <class Interior>
[[nodiscard]] int exchange_halo(std::span<double> u, int left, int right, MPI_Comm comm,
                                Interior&& interior) {
    if (u.size() < 4) {
        return MPI_ERR_ARG;
    }
    const std::size_t last = u.size() - 1;
    std::array<MPI_Request, 4> requests{MPI_REQUEST_NULL, MPI_REQUEST_NULL, MPI_REQUEST_NULL,
                                        MPI_REQUEST_NULL};

    // Post the receives first, so a matching send finds its receive already waiting.
    int rc = MPI_Irecv(&u[0], 1, MPI_DOUBLE, left, 0, comm, &requests[0]);
    if (rc == MPI_SUCCESS) {
        rc = MPI_Irecv(&u[last], 1, MPI_DOUBLE, right, 1, comm, &requests[1]);
    }
    if (rc == MPI_SUCCESS) {
        rc = MPI_Isend(&u[1], 1, MPI_DOUBLE, left, 1, comm, &requests[2]);
    }
    if (rc == MPI_SUCCESS) {
        rc = MPI_Isend(&u[last - 1], 1, MPI_DOUBLE, right, 0, comm, &requests[3]);
    }
    if (rc != MPI_SUCCESS) {
        return rc;   // only reachable with a non-default error handler
    }

    interior();

    return MPI_Waitall(static_cast<int>(requests.size()), requests.data(), MPI_STATUSES_IGNORE);
}
```

Not compiled against a real MPI library (see the note at the top of this file).

Performance rules:

- **Message size drives everything.** Small messages are latency-bound; the fix is aggregation,
  not a faster network. Large messages are bandwidth-bound. Find the crossover on your fabric with
  the OSU micro-benchmarks.
- **Eager vs rendezvous protocol**: below a threshold the sender pushes without a handshake (low
  latency, buffer copy); above it, a rendezvous negotiates the transfer, which can then be
  zero-copy. The threshold is tunable per implementation and transport. In UCX it is
  `UCX_RNDV_THRESH` (default `auto`; it accepts separate `intra` and `inter` node values), and
  `ucx_info -c` prints the configuration in effect. Look up the variable for your MPI library and
  fabric, and measure before and after.
- **Derived datatypes** avoid manual packing and let the MPI library use hardware scatter/gather -
  but a badly-shaped datatype can be slower than packing by hand. Measure.
- **Never call a collective inside a conditional that not all ranks evaluate identically.** That is
  a hang, not a slowdown, and it will appear only at scale.

## 5. Collectives

The cost of a collective depends on the algorithm the library picks, which changes with message
size and rank count. What follows from the definition of each operation (P ranks, n bytes per
rank):

| Collective | What its definition implies | Notes |
|---|---|---|
| `Barrier` | No data; a tree needs about log2(P) rounds | Its measured time is mostly the lateness of the slowest rank |
| `Bcast` | n bytes reach every rank; a tree needs about log2(P) rounds | Libraries switch algorithm with message size |
| `Reduce` / `Allreduce` | Every rank contributes n bytes, the result is n bytes | The collective that dominates data-parallel training |
| `Alltoall` | Every rank sends to every rank: P - 1 messages per rank, P(P - 1) in total | The scaling hazard: it loads the bisection of the network |
| `Allgather` | Every rank ends with n x P bytes | Memory as well as network cost grows with P |

Two facts to state whenever a reduction is involved:

1. **Reductions are not bit-reproducible by default** - the library may choose a different tree per
   run or per message size. If reproducibility is required, set the implementation's deterministic
   flag or perform a fixed-order reduction manually, and accept the cost.
2. **Alltoall is the thing that stops scaling.** FFTs, transposes, and sorting are alltoall-bound.
   Before scaling such a code to 4x the nodes, compute the bisection-bandwidth requirement.

Tune and verify with the library's own controls and logs: Open MPI reads any MCA parameter from
an environment variable named `OMPI_MCA_<parameter>`; UCX reads `UCX_*` variables
(`UCX_LOG_LEVEL=info`); libfabric logs with `FI_LOG_LEVEL`; for MPICH, list the control variables
of your build. Use the OSU Micro-Benchmarks (`osu_latency`, `osu_bw`, `osu_allreduce`) to
establish the machine's ceiling before judging the application.

## 6. MPI + X

The standard shape at scale: **one MPI rank per NUMA domain or per GPU**, threads or a GPU inside.

```
node ┌─────────────────────────────┬─────────────────────────────┐
     │ NUMA 0: rank 0 + 24 threads │ NUMA 1: rank 1 + 24 threads │
     │         GPU 0, NIC 0        │         GPU 1, NIC 1        │
     └─────────────────────────────┴─────────────────────────────┘
     Bind each rank to its NUMA node, its GPU, and its NIC. Getting this wrong
     costs performance and is invisible in the code.
```

Thread-safety level matters. The four levels, weakest first: `MPI_THREAD_SINGLE`,
`MPI_THREAD_FUNNELED` (only the main thread, the one that initialized MPI, makes MPI calls),
`MPI_THREAD_SERIALIZED` (any thread, one at a time), `MPI_THREAD_MULTIPLE` (any thread, at any
time; it can cost more because the library must lock internally). Request the weakest level that
works with `MPI_Init_thread` and check the level it returns in `provided`.

For GPU codes, use **CUDA-aware / GPU-aware MPI**: pass device pointers directly so the library uses
GPUDirect RDMA instead of staging through host memory. Verify it is actually enabled. For Open MPI:
`ompi_info --parsable --all | grep mpi_built_with_cuda_support:value`.

## 7. RDMA, libfabric, UCX

```
Application
    │
    ├── MPI (MPICH, Open MPI, Cray MPICH) ──┐
    ├── NCCL / RCCL ────────────────────────┤
    └── Direct verbs / one-sided libs ──────┤
                                            ▼
                             UCX  or  libfabric (OFI)      ← the transport abstraction layer
                                            │
                          ┌─────────────────┼──────────────────┐
                     InfiniBand         RoCE v2          Slingshot / UET / EFA
```

RDMA gives one-sided reads and writes into pre-registered remote memory without involving the
remote CPU. The costs to plan for: **memory registration is expensive** (pin pages once and
cache the registrations), a connected queue pair per peer consumes NIC resources, which scales
poorly to all-to-all connectivity at large P, and RoCE v2 depends on how the Ethernet fabric
handles loss and congestion, which is the network team's configuration, not the application's.

Diagnostics: `ibstat` and `ibv_devinfo` (device and port state), the perftest programs
(`ib_write_bw`, `ib_write_lat`, `ib_read_bw`, `ib_read_lat`), `ucx_info -d` (transports UCX can
use), `fi_info` (libfabric providers), and `UCX_LOG_LEVEL=info` / `FI_LOG_LEVEL=info` to see which
transport was actually selected. Check this first: a job that silently fell back to TCP looks like
a slow network.

## 8. Interconnects and topology

| Fabric | Where | Character |
|---|---|---|
| **HPE Cray Slingshot-11** | El Capitan, Frontier, Aurora (TOP500, November 2026) | The interconnect of the HPE Cray EX systems on the list |
| **InfiniBand** | JUPITER and many GPU clusters | RDMA fabric with its own link and transport layers; generations are named by speed (NDR, XDR) |
| **Ultra Ethernet (UEC Specification 1.0, 11 June 2025; 1.1 since)** | Multi-vendor consortium specification | An Ethernet and IP stack for AI and HPC with its own RDMA transport and congestion control |
| **AWS EFA** | AWS HPC and ML instances | OS bypass through the Scalable Reliable Datagram (SRD) protocol; used through libfabric |
| **NVLink / NVLink Switch** | Inside NVIDIA nodes and racks | Scale-up domain between GPUs: 900, 1,800 or 3,000 GB/s per GPU by generation (NVIDIA) |
| **UALink 200G 1.0** | Open scale-up specification (UALink Consortium) | 200 Gb/s per lane, up to 1,024 accelerators in a pod |
| **Proprietary (LingQi on LineShine, Tofu interconnect D on Fugaku, and others)** | Specific supercomputers | Read the site documentation; topology-aware placement is usually mandatory |

Topology shapes the answer:

```
FAT TREE / CLOS      full bisection if provisioned; oversubscription ratios are the thing to ask about
DRAGONFLY            groups with all-to-all inside, sparse global links; adaptive routing essential;
                     job placement across groups matters a great deal
TORUS (3D/6D)        neighbor communication is cheap, distant is not; map the domain to the topology
RACK-SCALE (NVL72)   a single scale-up domain of 72 GPUs; treat as one node for parallelism
```

Ask the site for the topology, then use topology-aware placement (`--switches` in Slurm, topology
plugins, `hwloc`) so a tightly-coupled job lands within one group. A job scattered across a
dragonfly's global links competes for them with every other job.

## 9. Parallel I/O

I/O is the most common reason a well-tuned computation still misses its deadline.

| Layer | Notes |
|---|---|
| **Lustre** | Stripe count (`-c`) and stripe size (`-S`) are the tuning knobs: `lfs setstripe -c 8 -S 4M dir` sets the layout new files in `dir` get; `lfs getstripe` shows it. Wide striping for large shared files, a single stripe for many small per-rank files |
| **IBM Storage Scale (GPFS)** | Block size and prefetch; similar principles |
| **Managed parallel file systems in the cloud** | Check the per-client and aggregate limits |
| **MPI-IO** | Collective I/O (`MPI_File_write_all`) lets the library aggregate small writes into large ones |
| **HDF5 / ADIOS2 / netCDF** | Self-describing formats with collective backends; ADIOS2 also targets streaming and in-situ use |
| **Burst buffers / node-local NVMe** | Stage in and out; the checkpoint target of choice on modern systems |

Anti-patterns with names: **N-to-1** (all ranks write to one file without collective I/O -
serializes on locks), **N-to-N** (every rank writes its own file - a million-file directory that the
metadata server cannot survive), and **small-write storms** (unaggregated writes below the stripe
size). The fix is nearly always collective I/O with aggregation, or a format library that does it.

Measure with **Darshan** - it instruments the job and reports what the application did to the
filesystem, including I/O nobody had measured.

## 10. Fault tolerance and checkpointing

On a large machine a long job should expect a failure. The relevant arithmetic is the first-order
optimal checkpoint interval (J. W. Young, Communications of the ACM 17(9), 1974; refined by
J. T. Daly, Future Generation Computer Systems 22(3), 2006):

```
   T_opt ≈ sqrt( 2 · C · MTBF )          C = checkpoint cost, MTBF = mean time between failures

   C = 60 s, MTBF = 6 h (21600 s)  ⇒  T_opt ≈ sqrt(2·60·21600) ≈ 1610 s ≈ 27 min
   Efficiency lost to checkpointing ≈ sqrt(2C/MTBF) ≈ 7.5%
```

Techniques that lower C: multi-level checkpointing (the SCR and VELOC libraries: write to node-local
storage first, flush to the parallel file system later), incremental checkpoints, and
compression. Techniques that raise MTBF-effective: node health checks before job start, and
requeue-with-checkpoint policies in the scheduler (`--requeue`, `--signal=B:USR1@120` to catch a
preemption signal and checkpoint before dying).

## 11. Diagnosing a distributed performance problem

```
1. Is it compute, communication, I/O, or imbalance?
   mpiP (cheapest), Score-P summary, or Nsight Systems with --trace=cuda,nvtx,mpi,nccl for GPU jobs.
   Report the four-way split before anything else.

2. If communication: is it latency (many small messages) or bandwidth (few large)?
   Message-size histogram from mpiP/Score-P. The fixes are opposite.

3. If imbalance: which rank, and is it always the same one?
   Same rank every time  → decomposition problem or that rank has extra work (rank 0 doing I/O).
   Random rank each time → straggler: a slow node, a thermal issue, a noisy neighbour, or
                           OS jitter amplified by collectives (the classic "OS noise" result:
                           tiny per-node interruptions become large at scale because every
                           collective waits for the unluckiest node).

4. If I/O: Darshan. Then stripe settings, collective I/O, and aggregation.

5. Compare against the machine's ceilings, not against nothing:
   osu_allreduce / nccl-tests for the fabric, IOR/mdtest for the filesystem, STREAM per node.
   An allreduce time means nothing until you know what the fabric's own benchmark gives.
```

Scale the investigation down: reproduce at 8 nodes, then 64, and look for the point where the metric
departs from the model. A problem that only appears at 4096 nodes is usually topology, congestion,
or a collective algorithm switch - all of which are visible in the trend, not in a single large run.
